# Model sync

Verified players share the player model they wear through the
[Sith cloud](sith-cloud.md), so others can see it without hunting for the file. Sol
asked for it on 11/11/2026, with Krovos (who runs the Sith cloud) on board.

**Status:** implemented, not verified in game or against a live Sith cloud. The
client's side is this repository's (the checks and the cloud calls in
[sjk-model-sync](../crates/sjk-model-sync/src/lib.rs), the client in
[model_sync.rs](../crates/sjk-viewer/src/model_sync.rs)); the hub's ticket and the
Sith cloud's `/models` are built in their own (private) repositories and go live when
they are deployed.

## Who can do what

- **Upload or update:** players with a JoF or Sith tick ([identity](identity.md)).
  Jawa, gold-only and unverified players cannot. Nobody owns a name: any of them may
  push a new version of an uploaded model. Abuse is punished afterwards (hub ban),
  which every version's record makes possible.
- **Names from the hosts' own packs** (the Sith cloud's curated PK3s) can be updated
  too (Sol, 11/11/2026): a verified player may upload a newer version of a model one of
  those packs holds. The pack itself is never changed; the synced version is saved as
  `zzz_sjk-model-<name>.pk3`, which loads after the hosts' `zz_` packs, so it is the one
  the game uses.
- **Download:** everyone. Nothing downloads unless the player asks.

Changes go live at once, with no review queue: the tick is the trust.

## Upload

1. Share or Update on the [Model sync page](#the-model-sync-page) (for JoF and Sith
   verified players), or `sharemodel [<name>]` (also `modelsync share [<name>]`) in the
   console (the worn model without a name). The client gathers what the model needs
   wherever it is installed (a folder, or a large PK3 with other things in it; see
   [What a share takes](#what-a-share-takes)) and packs it into a new PK3
   ([`pack`](../crates/sjk-model-sync/src/pack.rs)).
2. The client checks the pack itself (the same checks as the server), so the player
   learns what is wrong before sending, with how to fix it (smaller textures, fewer
   long sounds, a file to remove). It says what went in: the files and size, how many
   sounds, the voice it uses when its own is not shared, how many files came from
   outside the folder, and what the model names that this PC has nowhere.
   `modelsync check [<name>]` says the same without sending.
3. The client asks the hub for an **upload ticket**: a short signed note (key, tick
   group, model name, content MD5, ten minutes valid), signed with the hub's ed25519
   key. The hub never sees the file.
4. The client sends the PK3 and the ticket straight to the Sith cloud. The server
   checks the signature against the hub's public key (its config), checks the pack
   again, and publishes it as the name's next version, also over a name the hosts'
   packs hold. If the same content (same MD5) is already there, it only links it and
   nothing is stored.

## What a share takes

[`gather`](../crates/sjk-model-sync/src/gather.rs) collects the model (Sol, 24/11/2026,
after Rollembones' hub #313: shared models had no voice and lost shaders):

- **Its folder**, `models/players/<name>/`: the mesh, skins, textures, a rig model's
  manifests and glTF, the voice tables (`sounds.cfg`, `sounds_<skin>.cfg`) and
  `animevents.cfg`.
- **Its shaders, from any `.shader` file**: every shader named in its folder, wherever
  it is defined (community packs keep many models' shaders in one file), goes in
  `shaders/<name>.shader`.
- **Its voice**: the folder its `sounds.cfg` names, `sound/chars/<voice>/`. When that is
  `<name>`, it is taken as it is; a voice folder of another name is copied to
  `sound/chars/<name>/` (a skin's own voice to `sound/chars/<name>/<skin>/`) and the
  table rewritten to point at the copy. A voice the retail game has (`jan`, `kyle`), even
  partly, is not taken: everyone has it.
- **Its animation sounds**: a sound `animevents.cfg` plays from elsewhere (with its
  numbered variants, `step1` to `step4`) is copied under `sound/chars/<name>/x/` and the
  event rewritten; the retail game's stay as they are.
- **What it uses from outside its folder**: a custom texture or shader its skins or mesh
  name, or a texture its shaders read, is copied under `models/players/<name>/x/...`
  (the path after `models/players/`, or the whole path) and every reference rewritten.

What the retail game has (its `assets*.pk3`) is never taken or moved. A texture or
shader named nowhere on this PC is reported, as it shows plain for everyone.

## What a pack may contain

The checks live in one crate, `sjk-model-sync`, used by the client before sending,
the Sith cloud before publishing, and the client again before loading a download, so
viewers are protected even if the server is wrong. One rule fails the whole pack.

- **One model per pack**, `models/players/<name>/...`, the name `a-z 0-9 _ -`, up to
  32 characters. Paths are lowercase printable ASCII, `/`-separated, with no `..`, no
  absolute path, no duplicate, no part starting or ending with a space, and none of the
  characters Windows refuses in a file name; spaces and brackets are fine
  (`screenshot 1 (front).jpg`), as they are only names inside the stored PK3.
- **A stock model or a rig model.** A stock model has a `.glm` (parsed by
  [sjk-model](../crates/sjk-model/src/lib.rs), so a broken or oversized mesh is
  refused) and `.skin` files (plain text). A [rig model](rig-models.md) has
  `sjk_rig.cfg` (and `sjk_rig_<variant>.cfg` for its variants, plain text) with its
  glTF: a `.gltf` and the `.bin` buffers it names beside it, or a `.glb`, read by the
  game's own glTF reader, so a broken model, or a buffer outside the folder, is refused.
- **Images:** `.tga`, `.jpg`, `.png` (the header is read: real image, size capped).
- **Shaders:** at most one `shaders/<name>.shader`, whose every shader name starts
  with `models/players/<name>/`, so it cannot redefine a saber, world or UI shader.
  Community shader files often define their sibling models' shaders too
  (`krovos.shader` holds `krovos2`'s): when packing, the client keeps only the model's
  own and leaves the rest out ([`pack`](../crates/sjk-model-sync/src/pack.rs)).
- **Model tables:** `sounds.cfg`, `sounds_<skin>.cfg` and `animevents.cfg` in the
  folder, plain text; a voice table's first one-word line names its voice folder (`a-z
  0-9 _ - /`, no `..`); lines with spaces or quotes before it, such as JoF's
  Mandalorians' `breathes "0"`, are settings, passed over as the client passes them.
- **Sounds, only under `sound/chars/<name>/`:** `.wav` (RIFF with a format the game
  plays: PCM, ADPCM or MP3 in WAV, 1 or 2 channels, 4-48 kHz) and `.mp3` (a frame header
  within 64 KB after any ID3 tag: many community MP3s start with zeros). Sounds anywhere else are refused, so a pack can never change Kyle's
  voice, a weapon or another model's voice for whoever loads it (since 24/11/2026).
- **Nothing else:** no other `.cfg` (`animation.cfg`), `.menu`, `.qvm`, `.dll`, `.bsp`,
  `.sab`, emotes or other folders.
- **Limits** (`Limits::DEFAULT`, raised on 11/11/2026 after checking the Sith cloud's
  137 skin packs: 132 pass, against 97 before; on 24/11/2026 the PK3 from 25 to 40 MB
  and the unpacked size from 128 to 160 MB, for the voices):

| Limit | Value |
|---|---|
| PK3 size | 40 MB |
| Unpacked size | 160 MB, and each entry at most 1000 times its packed size (200 until 24/11/2026: silent WAVs and flat textures reach 350) |
| Files | 512 |
| Texture side | 4096 pixels |
| All textures unpacked (RGBA) | 256 MB |
| Vertices, every GLM LOD and glTF together | 300 000 |
| `.skin`, `.shader` and `sjk_rig*.cfg` text | 256 KB each |
| `.gltf` JSON | 16 MB |
| Sounds | 32 MB together, 2 MB each |

Clients from before these rules (2026.1124.1 and older) check downloads with the old
ones, so they refuse a pack with sounds; the auto-update brings them over.

### Rig models: the author's leave

Rig models are often taken from other games, whose assets SJK never hosts or passes
between players (AGENTS.md); a player's own model with an Unreal-style rig is welcome
(Sol, 11/11/2026). The client cannot tell them apart, so sharing a rig model asks
first: the first Share (or `sharemodel <name>`) only says "Share only a model you
made, or one its author lets you share: press Share again to confirm"; a second press
within a minute, or `sharemodel <name> mine`, shares it. The sender's key is kept with
every version, and staff roll back and ban as for any other abuse.

The Sith cloud also limits uploads: 5 a day per player, one update an hour per name.

## Versions and staff

The Sith cloud keeps every version of a name with who sent it (the player's key, from
the ticket) and when. Staff can roll a name back to an earlier version in one press;
players who take updates get the old one back at their next check. The bad version's
sender is then dealt with through the hub (ban).

## The Model sync page

`modelsync` in the console, Settings > Mods > Model sync, or the Profile page's Share
my model opens it ([model_sync_page.rs](../crates/sjk-viewer/src/model_sync_page.rs),
drawn in the SJK UI's look in every menu style). It asks the Sith cloud for its list
when it opens and on Refresh, and lists the models this game has that are not the
game's own, then those shared on the cloud it lacks, the worn one first (marked
"Worn"), with a search over the names. Each row says where the model stands ("On the
cloud: v3", "In the Sith cloud's packs", "Not shared", "Downloaded v2") and offers:

- **Share** (a model nobody shared) or **Update** (one on the cloud, or in the hosts'
  packs): only to players with a JoF or Sith tick, or staff. It runs
  `sharemodel <name>`.
- **Get players' models** (beside Refresh): `getmodel all`, the shared models of the
  players on the server that this game lacks, or downloaded an older version of (since
  27/12/2026); the lines name those nobody shared.
- **Download**: a version on the cloud this game did not fetch (none fetched, or an
  older one), even of a model it has from elsewhere: the shared version then wins over
  the local copy, as the player chose (since 11/11/2026; before, an installed model
  offered only Update, so `rollem`'s shared version could not be fetched). It runs
  `getmodel <name>`.
- **Delete** (since 30/11/2026, Hormorn's idea): a model model sync downloaded. The
  first press asks, the second within a minute runs `deletemodel <name>`, which deletes
  the file model sync wrote for it (`zzz_sjk-model-<name>.pk3`, the one its record names,
  nothing else) and its line of the record. A game that loaded it keeps it until the next
  map. A model installed any other way offers no Delete. `deletemodel <name> yes` (or
  `modelsync delete <name> yes`) deletes without asking.

The page's foot shows the last lines model sync said (the same as the console's) and
"Working..." while a job is on its way, and whether `cl_autoModels` is on. Keys: type
to search, Up/Down to choose a row, Tab, Left and Right between the buttons, Enter to
press, Esc to close; the mouse clicks and the wheel scrolls.

## Viewing

- `cl_autoModels` (0, Settings > Mods, "Shared player models"): download, by themselves, the
  synced models of players you meet, and their new versions at the Sith cloud's
  hourly check. Off by default. A model nobody shared yet, or whose download failed, is
  asked for again after ten minutes (since 27/12/2026; before, once until the game was
  restarted), and one version is tried three times a session at most.
- Off: the console names the models of the players here this game lacks, each once a
  session, and how to get them (since 27/12/2026); inspecting a player (the Inspect key pins their card) whose model is missing
  says once in the console how to get it; `getmodel <name>` or the Model sync page's
  Download fetches it.
- On, a met player's model the game already has is fetched only when it is a name of
  the hosts' packs with a shared version (the newer one wins over the pack).
- `modelrollback <name> <version>` (staff) asks the hub for a rollback ticket and
  makes that version current again.
- A download goes where Sith cloud files go (`base`, or `assets/S/base`). In a game it
  shows at once (since 24/11/2026): the client mounts the map's files again on a worker,
  as `rig_reload` does, and the players whose clientinfo names the model load it ("X
  shows now"). The shader scripts stay those the map loaded, so a downloaded model's
  shader effects (glow, animated stages) come with the next map; its textures show at
  once. Outside a game it loads with the next map.

## Wire

### Hub: upload ticket

`POST /v1/model-sync/ticket`, signed, `{"model":"<name>","md5":"<content md5>"}`
(the name as [`valid_name`](../crates/sjk-model-sync/src/lib.rs), the 32 hex digits of
`Checked::content_md5`). Answers `{"ticket":"<ticket>","expires":<unix seconds>}`.
Refused: 403 `not_registered`, 403 `not_allowed` (no JoF or Sith tick), 400
`bad_body` / `bad_model` / `bad_md5`, 429 `rate_limited` (10 tickets a day a person).

Staff: `POST /v1/staff/model-sync/rollback`, signed, `{"model":"<name>","version":<n>}`,
answers the same with a rollback ticket (staff log `model_rollback`).

A ticket is `<payload>.<signature>`, both base64url without padding: the payload is
JSON `{"v":1,"act":"upload"|"rollback","key":"<key id>","tick":"jof"|"sith"|"staff",
"model":"<name>","md5":"<content md5>"|null,"version":<n>|null,"exp":<unix seconds>}`
(ten minutes after it was made), the signature Ed25519 over the payload's bytes with
the hub's model sync key. The Sith cloud holds that key's public half.

### Sith cloud: `/models`

Its address is the Sith cloud's `files` address (from `GET /v1/content-sources`)
without its last `/repository`.

- `GET /models/index.json`: `{"models":{"<name>":{"version":<n>,"size":<bytes>,
  "md5":"<file md5>","content_md5":"..","at":<unix>}},"packs":{"<name>":{"group":"..",
  "file":".."}}}`: the uploaded models' current versions, and the names the hosts' own
  PK3s already hold (the Sith cloud card has those packs; an upload under such a name is
  a newer version over it).
- `PUT /models/<name>`, header `Authorization: SJK-Ticket <ticket>`, the PK3 as the
  body (at most `Limits::DEFAULT.pk3_bytes`). Answers `{"version":<n>,"linked":<bool>}`,
  `linked` when the current version already had this content. Refused: 401
  `bad_ticket` (signature, time, act, name or MD5 not matching), 400 `rejected`
  with `"why"` (the [`Rejection`](../crates/sjk-model-sync/src/lib.rs) text), 413
  `too_large`, 429 `rate_limited` (5 uploads a day a key, one an hour
  a name). Errors are `{"error":"<code>"}`.
- `GET /models/<name>/<n>.pk3`: version `n`, `Range` as the repository's files.
- `POST /models/<name>/rollback`, a rollback ticket: makes version `version` current
  again; answers `{"version":<n>}`.

The host also has `sith-cloud versions <name>` and `sith-cloud rollback <name> <n>`.

### Client

A download is checked again (`sjk_model_sync::check`) and saved as
`zzz_sjk-model-<name>.pk3` in `base` (or `assets/S/base`), after the hosts' `zz_`
packs, so a newer version of one of their models wins; `GameData/sjk-model-sync.json`
records what it fetched (name, version, MD5), so only those files are ever replaced or
removed. What is downloaded is what the record names *and* is still on disk: a model
whose file the player deleted by hand reads as not downloaded (the page offers Download,
`getmodel` and `cl_autoModels` fetch it again) and the next save forgets it. Until
30/11/2026 the record alone counted, so such a model stayed "Downloaded" and could not
be fetched again (Hormorn's report). `getmodel` fetches what is asked; automatic
downloads skip a model the game already has, unless it is a hosts' pack name with a
shared version.

The Sith cloud's address comes from the hub's `GET /v1/content-sources` (its `sith`
list). The model sync thread keeps the address five minutes and, when the hub cannot
answer, the last one it gave. A refusal is said as one: "the SJK hub is busy" for a
`429` (the hub allows 30 requests a minute from one address, every endpoint together),
"not answering (HTTP 5xx)" while it restarts. Until 30/11/2026 every job asked the hub
again, and model sync's HTTP agent, which hands every answer over, read a refusal's body
as the list and said "the SJK hub's list of hosts is unreadable" (hub report #345, build
2026.1125.2).

## Verification

`cargo test -p sjk-model-sync --features client`: allowed and refused packs (paths,
types, the shader's names, images, GLM, limits, zip bombs), the packer's output
passing the checks, sounds (WAV and MP3 headers, only under the model's name, sizes),
the gatherer (a voice of another name moved and its table rewritten, shaders from a
shared file, outside textures copied and their references rewritten, stock files left
alone, animation event sounds), a download checked against its listing, the record replacing
only its own file, forgetting a model whose file was deleted by hand and deleting only
its own downloads. `sjk-jof-content`'s `a_refusal_from_the_hub_is_said_as_one` covers
a 429, 502 and 404 from the hub's hosts list. `sjk-identity`'s `model_tickets_come_back_with_a_serial` covers the
ticket request; `model_sync::tests` in the viewer the setting's default, the files
a share takes, the Delete job and its confirmation kept apart from a share's; `model_sync_page::tests` the page's buttons for each state, its status
words, the search, keys and clicks, and that it fits windows from 1280x720 to 4K;
`model_sync_page_shot` (ignored, GPU and game data) renders it. Not verified: an
upload and a download against a running Sith cloud and hub, and the page in game.

Known limits: a shared model's shader effects show from the next map (its textures at
once); textures named in a rig model's glTF outside its folder, and effects (`.efx`)
its `animevents.cfg` plays, are not shared; a sound over 2 MB refuses the share rather
than being left out.
