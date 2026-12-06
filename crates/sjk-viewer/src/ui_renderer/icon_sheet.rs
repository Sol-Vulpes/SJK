//! The settings icons past the UI atlas ([`crate::settings_icons::SHEET`]): an 8 x 8 grid
//! of [`CELL`] cells in a texture of its own, filled once at start. The atlas is full
//! (2048 x 8192, the tallest texture a device is asked for, its last cells lent by the
//! quick wheel), so the Esc menu's pictures and the Settings sub-headings drawn on
//! 03/12/2026 live here; 64 cells leave room for as many again.

use sjk_ui::TextureId;

/// Edge of one picture, as the icon atlas's cells.
pub(crate) const CELL: u32 = super::ICON_SIZE;
const COLUMNS: u32 = 8;
/// Pictures the grid holds.
pub(crate) const CELLS: u32 = COLUMNS * COLUMNS;
const SIZE: u32 = COLUMNS * CELL;
/// Its own range, apart from the feats' (`0x6500_0000`) and the others the renderer
/// tells apart.
const TEXTURE_BASE: u32 = 0x6600_0000;

const _: () = assert!(crate::settings_icons::SHEET.len() as u32 <= CELLS);

/// `TexturedQuad` texture naming picture `cell`.
pub(crate) fn cell_texture(cell: u32) -> TextureId {
    TextureId(TEXTURE_BASE + cell.min(CELLS - 1))
}

/// The picture `texture` names.
pub(crate) fn cell_of(texture: TextureId) -> Option<u32> {
    (TEXTURE_BASE..TEXTURE_BASE + CELLS)
        .contains(&texture.0)
        .then(|| texture.0 - TEXTURE_BASE)
}

/// The texture coordinates of picture `cell` (top-left and bottom-right), half a texel
/// inside it so a neighbour never bleeds in.
pub(super) fn uv_range(cell: u32) -> ([f32; 2], [f32; 2]) {
    let cell = cell.min(CELLS - 1);
    let (x, y) = ((cell % COLUMNS) * CELL, (cell / COLUMNS) * CELL);
    let uv = |x: f32, y: f32| [x / SIZE as f32, y / SIZE as f32];
    (
        uv(x as f32 + 0.5, y as f32 + 0.5),
        uv((x + CELL) as f32 - 0.5, (y + CELL) as f32 - 0.5),
    )
}

/// The grid and its bind group.
pub(super) struct IconSheet {
    group: wgpu::BindGroup,
}

impl IconSheet {
    /// Make the grid and put every sheet picture in its cell.
    pub(super) fn new(
        device: &wgpu::Device,
        queue: &crate::frame_queue::FrameQueue,
        layout: &wgpu::BindGroupLayout,
    ) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("SJK icon sheet"),
            size: wgpu::Extent3d {
                width: SIZE,
                height: SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: crate::ui_target::TEXTURE_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (cell, (name, bytes)) in crate::settings_icons::SHEET.iter().enumerate() {
            let icon = match image::load_from_memory(bytes) {
                Ok(icon) => icon.into_rgba8(),
                Err(error) => {
                    eprintln!("sheet icon {name}: {error}");
                    continue;
                }
            };
            if icon.dimensions() != (CELL, CELL) {
                continue;
            }
            let cell = cell as u32;
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: (cell % COLUMNS) * CELL,
                        y: (cell / COLUMNS) * CELL,
                        z: 0,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                icon.as_raw(),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(CELL * 4),
                    rows_per_image: Some(CELL),
                },
                wgpu::Extent3d {
                    width: CELL,
                    height: CELL,
                    depth_or_array_layers: 1,
                },
            );
        }
        let view = texture.create_view(&Default::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("SJK icon sheet sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("SJK icon sheet bind group"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        Self { group }
    }

    pub(super) fn group(&self) -> &wgpu::BindGroup {
        &self.group
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_name_their_cells_and_stay_apart_from_other_textures() {
        assert_eq!(cell_of(cell_texture(9)), Some(9));
        assert_eq!(cell_of(TextureId(TEXTURE_BASE - 1)), None);
        for cell in 0..CELLS {
            let texture = cell_texture(cell);
            assert_eq!(crate::blade_stills::cell_of(texture), None);
            assert_eq!(super::super::feat_pictures::cell_of(texture), None);
            assert!(super::super::map_edit_pictures::cell_of(texture).is_none());
            assert!(crate::setup_pictures::Picture::of_texture(texture).is_none());
            assert!(crate::cards::faces::index_of(texture).is_none());
            assert!(crate::chat_gifs::slot_of(texture).is_none());
            assert!(crate::medals::Medal::from_art(texture).is_none());
            assert!(crate::menu::emblem::EmblemLayer::from_texture(texture).is_none());
        }
        let (low, high) = uv_range(9);
        assert!(low[0] > 0.125 && low[0] < 0.126 && high[0] < 0.25 && high[1] < 0.25);
    }
}
