//! GPU work that may run out of video memory without ending the game.
//!
//! wgpu reports an error that no error scope captures to the device's default
//! handler, which panics ("wgpu error: Out of Memory"). Work done after a world is
//! built, on the render thread (the menu stage's model, a player's textures), runs
//! through [`capture`] instead, so a card short of memory loses that one model and
//! the game goes on. What the failed work made is invalid and must be dropped, not
//! kept in a cache: a later draw that binds it fails validation.
//!
//! A lost device (the driver gave up on it, or wgpu took a busy card for one:
//! [`crate::frame_lag`]) is named for what it is ([`watch_device_loss`]): wgpu drops the errors
//! of a lost device and only calls its device-lost callback, so the next buffer SJK
//! made was silently invalid and the first use of it panicked with "Buffer with '...'
//! label is invalid", a different crash for every buffer (about 130 hub reports in
//! December 2026). Now the loss is logged as it happens, and every panic after it is
//! reported as one "GPU device lost" crash.

/// Run `create` with wgpu's out-of-memory and validation errors captured: the
/// first one wgpu reported instead of the value.
pub(crate) fn capture<T>(
    device: &wgpu::Device,
    create: impl FnOnce() -> T,
) -> Result<T, wgpu::Error> {
    let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let value = create();
    let invalid = pollster::block_on(validation.pop());
    let exhausted = pollster::block_on(memory.pop());
    match invalid.or(exhausted) {
        Some(error) => Err(error),
        None => Ok(value),
    }
}

/// Make the errors nothing captures panic with what failed, not wgpu's bare "Out of
/// Memory": the operation and the label ("In Device::create_texture, label = '...'") on
/// the first line, which the crash report's signature reads, then the causes and how
/// much video memory SJK held. Small cards' crashes said only "Out of Memory" (Vin's and
/// Kushina's, 21/10/2026).
pub(crate) fn name_uncaptured(device: &wgpu::Device) {
    let held = device.clone();
    device.on_uncaptured_error(std::sync::Arc::new(move |error: wgpu::Error| {
        panic!("{}", described(&error, held.generate_allocator_report()));
    }));
}

/// What the crash report's first line says once the device was lost, so every crash
/// that follows a loss is one hub signature, whatever failed first.
pub(crate) const LOST_HEADLINE: &str = "GPU device lost";

/// The place crash reports give for a crash after a loss (the hub's signature reads the
/// file): this one, as the loss is the cause wherever the panic came from.
pub(crate) const LOST_LOCATION: &str = "crates/sjk-viewer/src/gpu_guard.rs";

/// What was known when the device was lost (the lines below [`LOST_HEADLINE`]), once it was.
static LOST: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Log a lost device and remember it, for [`end_if_lost`] and the crash report's panic
/// hook ([`lost_report`]). wgpu calls back on whichever thread hit the loss, inside its
/// own call and maybe with its locks held, so the callback neither panics nor calls
/// into the device: it reads the card's memory from Windows (DXGI) and keeps a line.
pub(crate) fn watch_device_loss(device: &wgpu::Device) {
    device.set_device_lost_callback(|reason, message| {
        // `Destroyed` only follows `Device::destroy`, which SJK never calls.
        if reason == wgpu::DeviceLostReason::Destroyed {
            return;
        }
        let details = loss_details(reason, &message, sjk_gpu_memory::high_performance());
        crate::log::progress(format_args!(
            "{LOST_HEADLINE}: {}",
            details.replace('\n', "; ")
        ));
        let _ = LOST.set(details);
    });
}

/// What is known of a loss: wgpu's reason and message, then the card's memory in use
/// against the budget Windows gave SJK, when DXGI says.
fn loss_details(
    reason: wgpu::DeviceLostReason,
    message: &str,
    card: Option<sjk_gpu_memory::VideoMemory>,
) -> String {
    let message = message.trim();
    let mut text = if message.is_empty() {
        format!("reason {reason:?}")
    } else {
        format!("reason {reason:?}, {message}")
    };
    if let Some(card) = card
        && let (Some(usage), Some(budget)) = (card.usage, card.budget)
    {
        text.push_str(&format!(
            "\nvideo memory {} of budget {} MiB, shared {} MiB, card {} MiB ({})",
            usage >> 20,
            budget >> 20,
            card.shared_usage.unwrap_or(0) >> 20,
            card.dedicated >> 20,
            card.name
        ));
    }
    text
}

/// End the game with a report naming the loss, once the device was lost and no
/// other panic did it first: nothing drawn after a loss shows. Called each frame on the
/// main thread, outside any wgpu call, so it can ask the allocator what SJK held.
pub(crate) fn end_if_lost(device: &wgpu::Device) {
    let Some(details) = LOST.get() else {
        return;
    };
    let mut text = format!("{LOST_HEADLINE}\n{details}");
    push_held(&mut text, device.generate_allocator_report());
    panic!("{text}");
}

/// The message and place a crash report gives a panic (`message` at `location`): as
/// they are while the device lives, and once it was lost, [`LOST_HEADLINE`] first, what
/// was known of the loss, then where and how the first error after it showed, at
/// [`LOST_LOCATION`].
pub(crate) fn lost_report(message: String, location: String) -> (String, String) {
    match LOST.get() {
        Some(details) => after_loss(details, message, &location),
        None => (message, location),
    }
}

fn after_loss(details: &str, message: String, location: &str) -> (String, String) {
    if message.starts_with(LOST_HEADLINE) {
        return (message, LOST_LOCATION.to_owned());
    }
    (
        format!("{LOST_HEADLINE}\n{details}\n\nthen at {location}:\n{message}"),
        LOST_LOCATION.to_owned(),
    )
}

/// Add the allocator's `report`, the video memory SJK held, to `text`.
fn push_held(text: &mut String, report: Option<wgpu::AllocatorReport>) {
    if let Some(report) = report {
        const MIB: u64 = 1 << 20;
        text.push_str(&format!(
            "\n\nvideo memory held by SJK: {} MiB in use, {} MiB reserved in {} blocks",
            report.total_allocated_bytes / MIB,
            report.total_reserved_bytes / MIB,
            report.blocks.len()
        ));
    }
}

/// The panic message for `error`, with the allocator's `report` when there is one.
fn described(error: &wgpu::Error, report: Option<wgpu::AllocatorReport>) -> String {
    use std::error::Error as _;
    let kind = match error {
        wgpu::Error::OutOfMemory { .. } => "Out of Memory",
        wgpu::Error::Validation { .. } => "Validation Error",
        wgpu::Error::Internal { .. } => "Internal Error",
    };
    let mut causes = Vec::new();
    let mut cause = error.source();
    while let Some(next) = cause {
        causes.push(next.to_string());
        cause = next.source();
    }
    let mut text = match causes.first() {
        Some(context) => format!("wgpu error: {kind} ({context})"),
        None => format!("wgpu error: {kind}"),
    };
    for cause in causes.iter().skip(1) {
        text.push_str(&format!("\n  {cause}"));
    }
    if let wgpu::Error::Validation { description, .. } | wgpu::Error::Internal { description, .. } =
        error
    {
        text.push_str(&format!("\n\n{}", description.trim_end()));
    }
    push_held(&mut text, report);
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    struct Cause(&'static str, Option<Box<Cause>>);

    impl std::fmt::Display for Cause {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(self.0)
        }
    }

    impl std::error::Error for Cause {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            self.1.as_deref().map(|cause| cause as _)
        }
    }

    #[test]
    fn an_uncaptured_error_names_what_failed() {
        let error = wgpu::Error::OutOfMemory {
            source: Box::new(Cause(
                "In Device::create_texture, label = 'menu picture'",
                Some(Box::new(Cause("Not enough memory left.", None))),
            )),
        };
        assert_eq!(
            described(&error, None),
            "wgpu error: Out of Memory (In Device::create_texture, label = 'menu picture')\n  \
             Not enough memory left."
        );
    }

    #[test]
    fn a_loss_says_why_and_how_full_the_card_was() {
        let card = sjk_gpu_memory::VideoMemory {
            name: "NVIDIA GeForce GTX 1060 3GB".to_owned(),
            dedicated: 3072 << 20,
            budget: Some(2800 << 20),
            usage: Some(2790 << 20),
            shared_usage: Some(410 << 20),
        };
        assert_eq!(
            loss_details(
                wgpu::DeviceLostReason::Unknown,
                "Out of memory\n",
                Some(card)
            ),
            "reason Unknown, Out of memory\nvideo memory 2790 of budget 2800 MiB, shared 410 \
             MiB, card 3072 MiB (NVIDIA GeForce GTX 1060 3GB)"
        );
        assert_eq!(
            loss_details(wgpu::DeviceLostReason::Unknown, "", None),
            "reason Unknown"
        );
    }

    #[test]
    fn every_crash_after_a_loss_is_one_signature() {
        let details = "reason Unknown, Parent device is lost";
        let (message, location) = after_loss(
            details,
            "Failed to get mapped range for buffer created with mapped_at_creation: \
             MapRangeError(Buffer with 'SJK world vertices' label is invalid)"
                .to_owned(),
            "wgpu-30.0.1/src/util/device.rs:72:14",
        );
        assert_eq!(location, LOST_LOCATION);
        assert_eq!(
            message,
            "GPU device lost\nreason Unknown, Parent device is lost\n\nthen at \
             wgpu-30.0.1/src/util/device.rs:72:14:\nFailed to get mapped range for buffer \
             created with mapped_at_creation: MapRangeError(Buffer with 'SJK world vertices' \
             label is invalid)"
        );
        // Another buffer, another place: the same first line and file.
        let (other, other_location) = after_loss(
            details,
            "wgpu error: Validation Error (In Queue::write_buffer)".to_owned(),
            "crates/sjk-viewer/src/gpu_guard.rs:35:9",
        );
        assert_eq!(other.lines().next(), Some(LOST_HEADLINE));
        assert_eq!(other_location, location);
        // The frame's own panic is kept as it is.
        let own = format!("{LOST_HEADLINE}\n{details}");
        assert_eq!(after_loss(details, own.clone(), "x.rs:1:1").0, own);
    }
}
