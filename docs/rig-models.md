# Rig models

A rig model is a player model drawn from a glTF file with its own skeleton (any
number of joints, fingers, face, cloth), animated by the game's ordinary
`_humanoid` animations. Built 14/10/2026 ([status](status.md#rig-models-gltf-players-with-their-own-skeleton)).

## Why this design

Three ways were weighed on 14/10/2026 before building this:

- **Bake the model onto Kyle's GLM skeleton** (re-skin it to JKA's 53 bones). Works
  with every client, but loses fingers, face and any extra bone, and every model
  needs hand weighting.
- **Replace the skeleton outright** (animate the glTF with its own clips). Needs
  every JKA animation re-made for each skeleton, and the server, saber traces and
  bolts all speak `_humanoid` bone numbers.
- **Hybrid, the one built:** keep `_humanoid` as a hidden driver and retarget its pose
  onto the rig every frame. The server, protocol, traces and animation numbers stay
  untouched; any skeleton works through a bone map; joints the map leaves out stay at
  rest today and can play the rig's own clips later (emotes, face).

A profile before the work (world shot `animation_cost_on_a_demo`, release build, a
19-player demo) measured pose, skinning and upload at 0.064 ms a frame with vertex
skinning already on the GPU, so the rig path is about looks, not speed.

## How it works

The player keeps a stock **driver** model, Kyle unless the manifest names another.
Its GLM and `_humanoid.gla` do everything they did before: the server's animation
numbers, the split torso and legs, look angles, saber and effect bolts, saber traces,
Force effects, cosmetics. Only its surfaces are not drawn, and its bolts are moved
onto the rig (below).

The glTF mesh is drawn in their place. Every frame, after the driver's bone matrices
are evaluated ([actor_pose_steps.rs](../crates/sjk-viewer/src/actor_pose_steps.rs)),
[rig_model.rs](../crates/sjk-viewer/src/rig_model.rs) poses the rig:

- a **mapped** joint takes its JKA bone's model-space rotation change from the base
  pose. At load, its bind pose is first turned so its direction to a chosen child
  matches the JKA bone's direction to its own child (an A-pose rig fits JKA's base
  pose this way); `Rest` joints (head, feet) keep their bind orientation;
- the joint mapped to `pelvis` also follows the pelvis translation, so jumps,
  crouches and rolls move the body;
- **unmapped** joints (twist bones, ears, face, cloth) keep their bind pose under
  their parent.

The result is a joint palette skinned on the GPU like any player
([gpu_skinning.rs](../crates/sjk-viewer/src/gpu_skinning.rs)), or on the CPU when
`SJK_GPU_SKINNING=0`. Posing costs one affine multiply per joint per player and
allocates nothing per frame.

### Feet on the ground

`scale auto` matches pelvis heights, but a rig whose legs and feet reach further below
its pelvis than Kyle's sinks (the first test model sank 2.6 to 3.2 units standing,
walking and running, of about 70 units of height; 1 crouched). So every frame
`RigModel::pose` plants the feet: the driver's lower ankle (`ltalus`, `rtalus`)
gives the ground (minus how far its ankle stands above its sole in the base pose,
the driver GLM's lowest drawn vertex, [`sole`](../crates/sjk-viewer/src/rig_model.rs)),
and the whole rig moves up or down so its own lower ankle (the joints mapped to those
bones) stands as far above that ground as in its bind pose. A clip stands its bind
soles on the same ground. After it the same model is within a unit of Kyle's soles
in those poses (a clip within a third standing), the rest being how each foot's toes
and heel tilt. The manifest's `lift <units>` raises (or lowers) the result by hand;
a rig without mapped ankles keeps the pelvis placement alone.

Since 05/11/2026 the soles plant instead of the ankles when both models have them
(`Soles`, `RigModel::with_soles`): each foot's lowest vertices (all within 1.5 units
of its bottom, heel to toes, at most 64), carried by their strongest bone or joint,
and every frame the rig's lowest sole point goes onto the driver's. Ankles alone let
a foot built otherwise float or sink as it tipped: solfox5's digitigrade foot turned
about a heel 10 units up and rose 1.5 units twice a step, its body bobbing 2 units
in a walk and 3 in a run. The rise is eased over 50 ms (`PLANT_EASE`, per actor in
`Scratch`; a first pose or a gap over 0.1 s plants at once): legs that reach otherwise
than the driver's land a step at another moment (solfox5's, 5 % longer, touched the
ground 2.5 units under Kyle's foot at the end of a run's swing), and planting each
frame exactly jolted the body that much in a frame. Eased, the walk moves at most 0.4
in a frame with the paws within 0.25 of Kyle's soles, the run 0.85 with them within
0.9 for a moment. The ignored test `walk_against_the_driver` prints both, frame by
frame. A digitigrade rig also wants its paw (`ball`) on JKA's foot and its long foot
riding with the shin (`map foot_l ltibia as thigh_l`, `map ball_l ltalus as thigh_l`):
JKA's ankle turns about a point near the ground, as the paw does.

### Dynamic joints (tails, capes)

A manifest's `dynamic <joint>` lines make the joints under each named one move on
their own ([rig_dynamics.rs](../crates/sjk-viewer/src/rig_dynamics.rs), 14/10/2026):
each is a point pulled by a spring towards where the animation puts it (stiffness 70
per second squared, damping 7 per second), held at its bone's length from its parent,
and each parent is then turned to point at its simulated child. So a tail lags and
bounces when the body moves and settles behind it. A side-to-side wag of 2.5 units at
the tip, 0.7 times a second, running down the chain, keeps it alive while the player
stands. Gravity pulls each point down, more towards the tip: 1600 units per second
squared by default (twice the game's), or the line's own value (`dynamic <joint>
<gravity>`, 0 for none). A tail's rest pose sticks out straight (the game it comes
from lets physics pull it down): the test model's rose 29 degrees from level, too high in
the game; with the default it hangs 24 degrees below (measured with the ignored test
`dynamic_chains_of_an_installed_rig`, `SJK_TEST_PACK` naming the pack). The named joint stays where the animation holds it. It all happens in the
model's space, per actor (`Scratch`): the chain answers the animation (steps, jumps,
turns of the hips, emotes). The player's run through the world and their turns reach it
only through `drag`, below.
A frame step over 0.1 s (a hitch, a teleport) starts the chain again where the
animation puts it. Under 60 frames a second each spring takes its frame in steps of at most
1/60 s (`SPRING_STEP`, 07/12/2026), so a chain swings and settles at 20 or 30 frames a
second as it does at 60, and a stiff one does not fly apart: one step of a long frame on a
spring whose natural period is under about three frames threw it further out each frame (a
stiffness of 2000 at 15 frames a second). At 60 and above a frame is one step, as before;
the pushes, limits and layers still run once a frame.

Each `dynamic` line sets its own chain (04/11/2026): after the joint, an optional bare
gravity (as before), then any of `gravity <n>`, `wag <units>` (0 for a cape, which
should not swing side to side), `stiffness <n>` (the spring, per second squared,
above 0; higher holds the chain closer to its animated shape), `damping <n>` (per
second, 0 or more; higher stops the swing sooner) and `nocollide`. Left out, each
keeps the tail's value above (wag 2.5, stiffness 70, damping 7, gravity 1600).
`limit <degrees>` keeps each bone of the chain under that angle from its animated
direction under its parent, off by default: the spring's lag is in game units, so
without it a bone shorter than the lag swings far on a small step (measured on a hair
rig: 117 degrees on a 1.3-unit lace bone). The bone tilts by half the limit at 2 units of
lag and only nears the limit beyond that, and the spring runs free of the bone. A hard
clamp was tried first and is why: the lag dwarfs a small limit, so the bone sat against
it and crossed to the other side in a frame whenever the lag turned round. The angles add
up down a chain, so hair that should barely move takes a few degrees. It takes 0 to 180, and
anything else rejects the manifest: `limit 180` means no limit, as if the word were left out,
and `limit 0` gives a joint that never tilts with its spring but still takes up pushes over a
few frames and, stacked with no children, swings on its lever. A limited joint
stacked on its anchor with no children, as a rig's single-joint hair strand or sleeve is,
has no bone to aim; it swings about its pivot instead, along the line to the
weighted middle of the vertices it carries. Without `limit` such a joint stays still.

`drag <n>` lets a chain feel the air as the player moves (0 by default, so nothing changes
without it). Each frame the actor's origin and legs' yaw give its velocity and turn, smoothed
at 10 per second so prediction's steps and other players' snapshots do not shake it, and turned
into the model's space. Each point then accelerates against that, by `drag` per second squared
for each unit per second at the tip and less towards the anchor, and against its own speed
round the player as they turn. So the steady lag at the tip is `speed * drag / stiffness`:
at the game's run of 250, drag 1 and stiffness 70 lag 3.6 units, which with a `limit` tilts
each bone 64 percent of it. Falling blows a chain up as a run blows it back. Movement counts up
to 800 units per second and turns up to 12 radians per second. A jump of more than 3000 units per
second is a teleport: it starts again at rest, whatever the yaw did, as do a gap of more than 0.1 s
and a change of where the origin comes from (another body on a reused mesh, or the local player's
prediction giving way to the interpolated origin in the free camera). An actor is only followed
while a chain of its rig has a `drag` or a `breeze`, and one whose origin is not read (no player
pose, a cut-off limb) stops at once.

A chain with `drag` also feels gusts (07/12/2026): the air an explosion or a Force wave moves
round the player, which it trails along as it trails behind a run
([effect_gusts.rs](../crates/sjk-viewer/src/effect_gusts.rs)). Every effect's camera shake
(`CameraShake`: explosions, heavy impacts) blows out from where it went off, as far as it
shakes the camera (its radius), at 80 units per second for each unit of its intensity, at most
600; a Force Push or Pull blows out from its caster, 350 units per second, 300 units far, while
its wave shows at the hand (one gust per caster, following it). Each rises over 80 ms, dies away
over 600 ms and falls off to nothing at its edge, by the presentation time, so in a paused or
slowed demo it stands still or slows down too; a caster's own wave does not blow it. Gusts are felt about the shoulders (24 units over the origin),
summed and turned into the model's space by the last facing (`Motion::blow`), and taken off
the chain's movement through the air (`Motion::wind`). At most 32 are kept, the oldest giving
way. A chain without `drag` does not feel them.

A wet player's chains (07/12/2026; rain or water,
[rendering.md](rendering.md#weather)'s wet players) hang heavier and blow less: at its
wettest a chain's weight is half as much again (`WET_WEIGHT`) and the air and the breeze move
it half as much (`WET_STILL`), so soaked hair and capes cling.

`breeze <units>` (19/11/2026) blows a chain in a gusting breeze, so hair and cloth stay alive
while the player stands, beyond the steady `wag` (0 by default, so nothing changes without it).
The units are how far the tip is held out at the strongest gust, as the spring balances it,
less towards the anchor: each point accelerates by `breeze * stiffness * strength` along the
breeze. Its strength swells and gusts between about a tenth and full over a few seconds, and
a gust reaches the tip half a second after the anchor (`BREEZE_TRAVEL`), so it runs down the
chain; its heading drifts 0.9 radians either side of 30 degrees in the world over a minute or so
(`breeze` in [rig_dynamics.rs](../crates/sjk-viewer/src/rig_dynamics.rs)). It follows the game
clock and the actor's facing (followed as for `drag`), so it blows the same way through the world
for every player, and a player turning sees their hair blow the other way; the pattern repeats
every 1000 seconds, which keeps the clock precise. An actor whose movement is not followed takes
its own clock and faces +X.

`taper <ratio>` (07/12/2026) makes each strand (the joints under one joint right below the
line's anchor) stiffer at its root than at its tip, as hair holds near the scalp and flows at
the ends: the first joint `ratio` times as stiff as the tip, the line's `stiffness` halfway on
a log scale (`taper^(1/2 - t)` times it, `t` from 0 at the first joint to 1 at the tip; a lone
joint keeps the line's), and the damping as the square root of that, so each joint is as
damped as before. With `taper 4` and the default 70 the first joint takes 140 and the tip 35:
the root follows the head closely and the tip trails and swings on further. Since the tip is
softer, its weight and the air also hang it a little further out; `shape` still keeps the
modelled curve. Under 1 it stiffens the tip instead. It is worked out once at load
(`tapered` in [rig_dynamics.rs](../crates/sjk-viewer/src/rig_dynamics.rs)) and costs nothing
a frame. 1, the default, keeps the chain as stiff all along.

`inertia <share>` (06/12/2026) lets a chain feel the player's change of movement as weight left
behind, which `drag` (the air, by speed) cannot give: stopping from a run, the hair swings on
forward and back; starting, cutting sideways or jumping it is left behind; landing it drops
on and bounces; turning on the spot it is flung out, and left behind as the turn starts and
carried on as it stops. Each point accelerates by the model's space's own acceleration
turned round (the movement followed as for `drag`, smoothed twice at 10 per second), plus
the turn's outward pull (spin squared times the point's reach from the up axis) and its
start or stop (`Motion::inertia` in [rig_dynamics.rs](../crates/sjk-viewer/src/rig_dynamics.rs)),
times the share, at the tip and less towards the anchor as `drag` is; at most 3000 units per
second squared, as a landing from a long fall stops about 1000 units per second in a few
frames. 1 is as a free weight would; less for hair that should only answer a little, more to
exaggerate it. The spring and `limit` still hold the chain, so with the default stiffness
(70) a stop from the game's run (250) swings a tip some units forward. The movement is
taken up as it is on the first step it is followed (a respawn on the move, another body on
the mesh), so it gives no jolt, and a teleport starts it again at rest. 0, the default,
changes nothing.

`vary <share>` (06/12/2026), 0 to 1, keeps the strands of a line from moving in lockstep. With
one setting for a whole head of hair, ten locks set swinging by a stop or a gust swing as one
board and settle as one. With the word each strand (the joints under one joint right below
the line's anchor, as for `thickness`) takes its own tempo, between `1 / (1 + share)` and
`1 + share` times the line's: its spring, weight, air, breeze and inertia times it and its damping times
its square root, so it swings that much faster or slower, as damped, and comes to rest, hangs
in the air of a run and leans in the breeze exactly where it would without the word. Its wag
and breeze also run up to `share` times half a second behind or ahead. The draw comes from
the strand's joint index (`strand_draw` in [rig_dynamics.rs](../crates/sjk-viewer/src/rig_dynamics.rs)),
so it is the same on every client and every load of the model, and locks next to one another
do not draw alike. 0.2 to 0.4 suits hair; 1 halves or doubles the tempo. It costs a multiply
per point. 0, the default, moves every strand alike.

`float` (07/12/2026) lets a chain float in water. Each frame an actor whose rig has such a
chain looks for the water's surface over it (`water_over` in
[actor_pose_steps.rs](../crates/sjk-viewer/src/actor_pose_steps.rs)): nothing if its feet,
24 units under the origin, are dry; over everything if the water reaches 64 units over the
origin (`WATER_REACH`); else the surface found to under 1.5 units by halving between the two,
seven point-content checks in all, turned into the model's space as the ground is. A point of
the chain under it rises instead of hanging, 400 units per second squared at the tip and less
towards the anchor whatever its `gravity` (so weightless hair rises too), is damped 10 per
second more, trails as the player swims as `drag 3` would and feels neither the breeze nor
`inertia`; above it, it hangs as before. Whether it is under is asked at each of the spring's
steps of 1/60 s. With the default stiffness the tip rises about 6 units over where it hangs
with no weight. Without the word, or with dry feet, nothing changes.

`shape` keeps a chain's modelled curve as it hangs (19/11/2026). Without it each joint's spring
pulls towards where the animation puts the joint in the model, so a strong `gravity` drags
every point down on its own and a styled strand hangs flat, while `gravity 0` keeps the
exported pose exactly (a coat's A-pose flare, hair that looks gelled). With `shape` the spring
pulls each joint towards where its animated bend puts it under its parent as the chain draws
it, so a parent's droop carries the rest of the strand with it. Gravity on such a chain is
heavier towards the root: each point's share is the part of the chain hanging from its bone
(1 for the first joint, one bone's share at a tip), so the strand bends most where it leaves
its anchor and its curve rides down on that. The wag adds only each bone's own share of it,
so the tip wags as far as without `shape` while the spring keeps up; with a soft spring the
bones' lags add up down the chain and it swings further (a four-bone strand at the default
stiffness: 6.3 units at the tip against 2.9). A `drag` or a `breeze` adds up down the chain
the same way, so a `shape` chain wants less of it. In a test strand two bones out to the side with
a 45 degree hook at the end, both ways dropping the tip about 20 units, the hook kept 34 degrees
with `shape` (gravity 400) and 19 without (gravity 1600); on an installed rig's back hair
(limit 22, 14 bends) gravity 800 changed the bends 2.7 degrees on average with `shape` and 7.2
without. A limited joint's tilt is measured from where its parent now holds it, so the limit
still bounds each bone.

A chain may fork, and joints may be stacked on one spot, as some rigs do. Each joint
is placed from where its parent now stands. A parent is turned towards its first child
with a real length; its other children follow that turn, and their own chains go on
from there. A bone under `MIN_BONE` turns nothing: its direction would only be the bind
matrices' rounding. Before this such a bone turned its parent at random each frame and a
fork's other branches aimed from a place they did not stand, so a hair rig jumped up to
137 degrees in a frame, measured with the ignored test
`dynamic_chain_motion_of_an_installed_rig` (`SJK_TEST_PACK` and `SJK_TEST_RIG` naming the
rig; a sway and bob, not a game animation); 13 after the fix, before any `limit`. The
test goes on to play the driver's walk and run (how far each swinging joint's skin moves
on them: a sway overstates it several times over, so tune body parts on these) and a stop
and a start over the game's 100 ms blend.

The body pushes the chains away. At load the rig builds a capsule (a segment
thickened to a radius) for each bone map entry on the driver's trunk and leg bones
(`COLLISION_BONES` in [rig_model.rs](../crates/sjk-viewer/src/rig_model.rs): pelvis,
the lumbar and thoracic bones, femurs and tibias) that aims at another joint, from
that joint to the one it aims at. Its radius is measured from the bind-pose vertices
whose strongest joint is that one, or an unmapped joint under it such as a twist
bone (the chains' own vertices left out): a quarter of them lie closer to the
segment, so it stays under the skin, and a joint carrying fewer than eight vertices
makes none. With the mannequin preset that is the pelvis, five spine joints, both
thighs and both calves. Each frame every chain point is held at its bone's length,
pushed out of the capsules it is not exempt from (its speed into them stopped) and
held at its length again. A point is exempt from its chain anchor's capsule and from
those it already lies in at rest, so a cape hanging from the back, or a tail root inside the
hips, is not shoved off its own body. A chain whose line says
`nocollide` passes through. `clearance <units>` on a line holds that chain so much further
out, since the capsules sit under the skin, but no further than each joint or bone's middle
lies at rest, so standing still moves nothing (0 by default; the at-rest exemption still uses
the plain radius). A limited chain takes up each push over a few frames (`PUSH_RATE`), since a push
of a unit turns a short bone tens of degrees, and its bones take up the spring's lag the
same way (`TILT_RATE`): a change of animation moves the body far in its tenth of a second
blend, and every bone of a chain tilting at once made the tip jump (measured on a
seven-bone cape when stopping and starting: 5.7 degrees in the first tick, then 0.6,
rising smoothly; the cost is that a fast leg can get about a unit further into a loose
flap for a moment). Each joint and the middle of its bone collide, each with its own at-rest
exemption, so a long bone no longer cuts through a leg its two ends miss, and a bone coming
out of the hips, its middle inside them at rest, still has its joint kept out of them. Moving
the joint moves the middle half as far, so a push on the middle moves the joint by twice the
middle's depth. This one applies to every colliding chain, with no option: an existing tail or
cape can look a little different near the body. The cloth between two chains and the mesh
itself are not checked, so a sharp pose can still show some through. The head and the arms
are only for a chain that asks. With `head` on its line (18/11/2026) the rig also measures a
capsule round the vertices carried by the joint on the head bone (`HEAD_BONE`, `cranium`; the
face's unmapped joints and the hair's anchors under it carry onto it, the chains' own vertices
are left out, and of several joints on that bone, such as ears, the one with no other above it
is the head). They are thinned to one per half-unit cell first (`HEAD_CELL`), so the head is
measured by its surface rather than by how dense its meshes are: on a measured rig a pair of
glasses held 8,600 of the head's 16,600 vertices. A head aims at no joint, so its segment runs
along the vertices' own long axis through their middle, as far as all but 2% of them reach each
way less the radius, so its rounded ends stay inside too. Half of them lie closer to the axis
than the radius (`HEAD_RADIUS_PERCENTILE`; the trunk's quarter gave half the head's width there,
with the eyes, teeth and mouth inside it), so it sits under the skin and the hair cap. Hair hanging past the face or behind the skull is then kept out of it, by its
`clearance` or as far as it lies at rest; a chain without the word ignores it, and a rig with
no such chain has no head capsule. With `arms` on its line the rig also measures
the upper arms and forearms (`ARM_BONES`) the same way, and a chain without the word ignores them. A rig
with no such chain has no arm capsules at all. An arm moves fast, so hair it pushes moves fast
too (measured on the empty-handed run: the largest step in 8 ms went from 1.3 units to 4.1;
to 2.2 with `drag` holding the hair behind the arms). A push high on a chain tilts everything
below it, so an arm against a cape's outer column shoved its whole edge, and as the arm swings with
the stride the edge seemed to copy the legs (measured on a five-column cape on the run: the outer
hem rose and fell 13.6 units per stride, 2.5 without `arms`; leg capsules made no difference). Give
`arms` to the middle columns only, or to none.

`hands` on a line (07/12/2026) keeps the chain out of the hands as well (`HAND_BONES`, `lhand`
and `rhand`), for hair a hand reaches into: in front of the chest in a two-handed stance, or
lifted to the head in an emote. Each hand's capsule runs from its joint past the one its map entry
aims at (the mannequin's `middle_01`) on down the joints with one child each to the fingertip, and
is measured round the hand's vertices and its fingers' together, though the fingers are mapped
joints of their own; the thumb, off to the side, mostly stays outside. The rest is as for `arms`:
a chain without the word ignores them, a rig with no such chain has none, and `skip lhand rhand`
lets a chain that asks through one. A held saber is not part of the rig's mesh, so its hilt
does not push. The capsules are only measured for a rig with dynamic chains, at most 64 of
them, and the check is a few vector operations per point and capsule.

`skip <bone>...` on a line (01/12/2026) names body parts its chain is not kept out of, by the driver bone the capsule stands on:
`pelvis`, `lower_lumbar`, `upper_lumbar`, `thoracic`, `lfemurYZ`, `rfemurYZ`, `ltibia`,
`rtibia`, the arms' `lhumerus`, `rhumerus`, `lradius`, `rradius`, the head's `cranium` and the
hands' `lhand`, `rhand`.
Several may follow one `skip`, and the word may come again. Each capsule carries its
part's bit (`part_bit`, `Capsule::part`), and a chain ignores the skipped ones as it ignores
the arms without `arms`. Any other word after `skip` makes the line, and the manifest, fail.
A skipped part lets the chain through it: a curtain of hair that skipped `thoracic`, so the
chest would not push it as the player leans forward, went through her back in a crouch.

`keepside <bone>...` on a line (01/12/2026), with the same names, pushes each point of the
chain out of those parts the way it lies of them at rest, rather than the nearest way. A
capsule pushes a point straight out from its axis, so a curtain of hair falling onto the
back as the player leans forward and looks down, a little to one side of the spine, was
pushed round that side and off it, the whole sheet with it (columns held together by
`within` go as one). With `keepside thoracic upper_lumbar lower_lumbar pelvis` it is
pushed straight back off the back, and a point that went through one of them comes out on
its own side, not the other. The side is taken across the capsule at rest, in its bone's
frame (`Chains::sides`), so it turns with the part: it suits the trunk better than a leg,
which turns far enough in a crouch (a raised thigh) to push out under itself. It costs a
turn and a square root more for a point inside such a part, nothing for one outside.

`drape` on a line (01/12/2026) keeps a push from turning the chain below the joint it
moves. Each joint's bone aims at the next joint as it is drawn, so a joint pushed out turns
the bone above it, and a chain with `shape` or a `limit` hangs each joint on from its
parent's turned bone: the whole chain below turned with it like a board, its tip standing
off the body several times as far as the push (a lock pushed 2 units out at its first
joint, 8 units below its root, turns by about 14 degrees, so a tip 30 units further down
stands some 7 units further out). A chain that drapes hangs each joint on from its
parent as it would hang with nothing pushing it (`State::hung`, each joint's frame turned by
its swing alone): the chain below a push is carried along by it, not turned, and lies close
along the body; where a lower joint meets the body itself, it is pushed there. Its swing,
the breeze and the air still turn the chain below as before; its spring runs free of the
pushes, as a limited chain's does, so the next frame's swing does not start where a push
left it. It costs one more frame per
joint of a chain that drapes and a turn for each parent, and nothing for other chains.

A `layer <outer> over <inner>` line keeps the chain under the first joint on its own side
of the chain under the second, as hair lying over a cape. Several lines with one outer
joint make a sheet of inner chains standing side by side. Each outer joint keeps to the
plane through its nearest inner bone at rest, which turns with that bone, staying out by
its chain's `clearance` or by what it has at rest if that is less. A fixed bone rather
than the nearest each frame, so the push never jumps. Inner chains move first; a joint
beyond their ends at rest, such as hair above a cape's top, takes no plane. The push is
one way: the cape pushes the hair and not the other way. The log names a `layer` line that
does nothing or something odd when the model loads: a joint with no `dynamic` line, a chain
over itself, or lines that go round in a circle.

`within <units>` at the end of a `layer` line (01/12/2026) holds the outer chain near the
inner one too: each of its joints stays no further from its inner bone (the same fixed
bone) than it lies at rest and that many units more, any way, the speed taking it further
stopped. Columns of a curtain of hair, each layered over its neighbour, then keep their
sheet together: a fast turn, a run or a push from the body cannot pull one away from the
next and stretch the hair between them. 0 keeps each as far as at rest; with several
lines on one outer joint the least `within` holds. It needs no plane: a joint that takes
none, a lock's tip hanging below its shorter neighbour or a joint in the corner where two of
its bones meet, is still held within its distance at rest from the nearest inner bone (beyond
the bone's end, from that end). On a measured ten-column curtain 13 of its 78 joints took no
plane and so had been pushed about freely. It holds at once, after the other pushes,
even on a limited chain, which eases those in over a few frames (`PUSH_RATE`, 12 a
second): a bound that lagged would let the sheet stretch on just the fast moves it is for.

Chains whose lines give a `thickness <units>` keep off one another, as strands of hair
that do not pass through each other: a ponytail swinging into the back hair, a ribbon
into a lock. They do it by strands: a strand is the joints under one joint right below
the line's anchor, so a `dynamic` line on a common hair root whose locks hang from it
gives a strand per lock, and the locks keep off each other too. Each joint of a strand,
and the middle of its bone, stays the two thicknesses away from every bone of another
strand, or as far as it lies at rest if that is less, so standing still moves nothing
and locks that start side by side (or at one root) are not shoved apart. Its speed
towards the other bone stops, as at the body. A strand's own joints never push each
other (a fork's branches are one strand), and a chain without the word neither pushes
nor is pushed. Both strands move: each joint keeps off the bones already moved this frame
where they now stand, and the others where they were drawn the frame before. It is the
bones that collide, as with the body, so the cloth between two bones far apart can still
meet another strand. It works with or without `nocollide`, which is about the body.

The cost stays low. Each strand is cut into pieces of four bones, and each frame every
piece gets a sphere round its bones (from where they were drawn), grown as they move; a
joint farther from a piece's sphere than the two thicknesses passes the whole piece: a
ponytail swinging behind the back hair, a ribbon by a far lock, the far end of a lock
from the joints at the root. (A sphere round a whole lock would not do on a head: the
locks all start at one root, so each lock's sphere would hold every other's.) The bones of
a near piece are kept side by side with their middles and how far they reach, so a joint
passes a far bone with one squared distance; a bone within that gets the full test, its
start, direction and inverse squared length prepared once a frame so it takes no division,
and how far the joint lay from it at rest is measured only for a bone the joint actually
touches, so nothing per pair is kept in memory. Neither skips a bone that would push. The `strand_cost` tests time it in a release
build: on a made-up head of 30 locks of 10 joints, and on an installed rig with
every chain given a thickness (`strand_cost_of_an_installed_rig`).

A chain kept out of the body (no `nocollide`) is kept off the ground too, so a long tail,
cape or plait lies on the floor when the player kneels or crouches rather than going
through it. Each frame a line traced straight down from the player's origin (`MASK_SOLID`,
96 units) finds the ground, taken as the plane through the point it met with that
surface's normal, in the model's space (turned with the legs' yaw and undone from the
player's `iModelScale`). Each joint stays at least its chain's `clearance` above it, and
never less than half a unit. A joint below it is laid on it at its bone's length from its
parent, on the side it already leans to (the bone's own, else the model's back), since
pushing a bone that hangs straight down straight up would leave it where it was; it stops
moving into the ground. A joint whose parent is further under the ground than its bone is
long is left alone: the body itself is under the floor there (some death poses sink the
head below it), and no chain can fix that. A player with no ground in reach, in the air,
has none. Nothing new goes in the manifest, so older clients still load the model.
A line that says `noground` (01/12/2026) keeps the body's push and leaves the ground out:
hair that should clear the legs but slide over the floor when the player crouches, rather
than be laid out flat on it at its bones' lengths and spread. A rig whose colliding chains
all say it traces no ground.

### Cloth sheets (capes)

The columns of a cape on `dynamic` lines alone know nothing of one another: where one is
pushed and its neighbour is not, the mesh between them creases or is crushed. A `cloth` line
names the columns' `dynamic` joints from one edge to the other, and they move as one piece:

```
dynamic cape_0 clearance 3.5 arms keepside pelvis
dynamic cape_1 clearance 3.5 arms keepside pelvis
dynamic cape_2 clearance 3.5 arms keepside pelvis
cloth cape_0 cape_1 cape_2
```

Each joint is a point with a weight. In steps of at most 1/120 s the points move by gravity,
the air (by how squarely the cloth faces it, with ripples running down it) and the player's
change of movement; then the bones get their length back, the cloth between two columns
stretches and narrows only a little, squares do not shear flat and the body's capsules push
out the points and the cloth between them. A joint is drawn turned with the cloth round it,
along its bone and across to its neighbours. Joints of the same number down the columns are
sewn together, so the columns should have as many joints each.

| Option | Meaning | Default |
| --- | --- | --- |
| `gravity <n>` | weight, units per second squared | 450 |
| `drag <n>` | the air's push square on; more is lighter cloth | 3 |
| `inertia <share>` | how much of the player's change of movement it feels | 0.6 |
| `damping <n>` | how fast its movement dies down on its own, per second | 1 |
| `breeze <n>` | the breeze at its strongest, units per second | 25 |
| `ripple <share>` | how strongly passing air ripples it | 0.15 |
| `bend <n>` | how stiffly it keeps its modelled shape, per second | 20 |
| `hold <n>` | how stiffly its top leaves the anchors as modelled, per second | 25 |

From the `dynamic` lines a sheet takes only what it meets: `clearance`, `arms`, `hands`,
`head`, `skip`, `keepside`, `noground`, `nocollide` and `float`. The springs' settings
(`stiffness`, `limit`, `drag`...) do nothing in it, nor does a `layer` line with it as the
outer chain; other chains may still lie over it.

- `keepside pelvis` on the columns keeps the cape behind the hips, and lays it out on the
  floor behind a player who sits or kneels.
- Do not `keepside` arms or shins: they swing right round the cape, and it jumps to follow.
- Give every column `arms`. (Chains on their own should not have it at the edges, where
  the arm shoves one column and not the next; a sheet shares the push.)

A `cloth` line that makes no sheet (a joint without a `dynamic` line, one chain in two
cloths) is named in the log, and its chains move on their own.

### Eyes

An `eyes <joint> [<joint> ...]` line names the rig's eye joints, which then look at the
player's look target: the player the game turns the head towards (`hasLookTarget`,
`cg_players.c:4279-4289`; the server sets it, as for an NPC watching a player). The head
turns only in yaw and only so far, and a stock model has no eyes, so the look ended
there; a rig's eyes look at the target's eyes (36 units over its origin,
`DEFAULT_VIEWHEIGHT`), up and down too, at most 30 degrees past where the head points,
and back to rest when there is no target. They ease there in about a tenth of a second
rather than snap. Each eye's rest is its bind pose, taken as looking at the model's
front (-Y), so the eyes should look straight ahead in the export.

Only the eye joint turns, about its own origin, so it should sit in the eyeball's middle
(the usual face rig). The joints under it stay where the head holds them: a rig may hang
its lids from the eye (an Unreal face rig's `eye_lid_upper_mid` is under `eye`), and lids
turning with the eye would drag the skin round it. The turn comes after the animation and
any clip and before the dynamic chains. A joint the line names that the glTF does not have
is logged when the model loads.

### Round light (anime faces)

A face modelled for anime is drawn flat in its own engine: its nose, lips and cheeks carry
real normals, so the game's light (and toon bands, `r_toonModels`) put a hard shadow beside
the nose and under the lips and break the face into patches. A `roundlight <material>
[<share>]` line (07/12/2026) lights that glTF material as if it were round: at load each of its
vertices' normals is turned by the share (0 to 1, 0.7 when left out) towards the direction
from the middle of all that material's vertices (their bounding box's centre) out to the
vertex (`round_normals` in [rig_model.rs](../crates/sjk-viewer/src/rig_model.rs)). The face
then shades as one smooth ball under any light, its side away from the light darker and the
nose no longer casting its own patch, and toon bands cross it in clean curves; 1 is a ball
outright, so a little less keeps some shape. For a whole head in one material the middle is
the skull's; for a face shell alone it lies just behind the face, which still turns the
cheeks out to the sides and the forehead up. A normal that would vanish (pointing straight
back at a share of a half) is kept. The last line on a material wins, names are
case-insensitive, and a material the glTF does not have is logged. Only the normals change,
once at load: nothing a frame.

### Outlines

An `outline <width> [#rrggbb]` line gives every surface a toon outline (06/12/2026), as
anime models have, `width` in game units, the colour black unless named. Tried in a game
on a player-sized anime model: 0.4 read as a thick line, 0.15 as the fine one wanted; much
under that (0.1) a line can drop under a pixel at a distance. `outline <material> <width> [#rrggbb]`
gives one glTF material its own, and `outline <material> none` none; a material's own
line wins over the line for every surface, and of two lines for the same, the later.
Material names are matched ignoring case; a line naming a material no surface has is
logged when the model loads.

```
outline 0.15 #2a1a1a    // every surface: a dark brown line
outline Hair 0.1 #3a2030
outline Eyes none       // eyes, mouth, lashes: no line
```

It is drawn as an inverted hull, the way such models draw theirs, built at load in
[rig_outline.rs](../crates/sjk-viewer/src/rig_outline.rs): each outlined surface gets a
shell, its vertices pushed out along their normals by the width, its triangles turned
the other way round, drawn with the shader `sjk/rigOutline` (unlit, the vertex colour,
which carries the line's colour). The game's culling hides the shell's side facing the
camera, so it shows only round the surface's edge, where it stands out behind it: a line
that follows the silhouette from every side, and where an arm crosses the body, along the
arm. The shell keeps every vertex's joints and weights, so it is skinned, swung by the
chains and planted with its surface; it costs one more draw of the outlined vertices and
nothing more per frame. Lines inside a surface (folds, the nose) are not drawn: they stay
in the texture.

The vertices at one place (a UV seam, a hard edge, where two surfaces meet) are pushed
along their normals' mean, or the shell would split open there; only normals less than
120 degrees apart are averaged, so a cloth's front and back layers, modelled as two at
one place, each keep their own. A material lit round ([Round light](#round-light-anime-faces))
is pushed along its normals as modelled, not as turned for the light. The shells are built after the feet are planted, so a
sole's shell, the width below it, does not lift the model. It replaces the outline
shells some packs model by hand, which need their own weights (copied from the skin
under them, or the chin shows black marks) and double the pack's vertices.

What wants `none`: a cut-out or see-through surface (hair cards, lashes, a veil) outlines
its whole triangles, not what its texture shows; a one-sided sheet drawn from both sides
(`cull disable`) shows its shell from behind as a dark layer, where a sheet modelled with
its back faces (as the add-on's two-sided cloth is) is fine.

### Bolts on the rig

The driver's bolts (`*r_hand`, `*l_hand`, `*head_top`, the feet, cosmetics, the
jetpack's `*chestg`) and the Force effect points (hands, head, lumbar for a carried
flag) sit where Kyle's bones put them, which misses a rig with other proportions.
`PlayerPreview::bolt` and `RigModel::retarget_bolt` move each one onto the rig: the
bolt keeps the driver's orientation (mapped joints turn as the driver's bones do)
and its offset from its bone, stretched by the limb's length ratio along the map's
`Toward` pair, but starts from the joint mapped to that bone (or to its nearest
mapped ancestor). A saber then sits in the rig's hand, a hat on its head. Saber
traces and hit boxes stay the driver's.

### The left hand on a two-handed hilt

Only the right hand holds the saber bolt. The left hand is placed like any other
joint: the driver's turns on the rig's own bone lengths, so a rig whose arms are
built otherwise than Kyle's grips beside the hilt, not on it. Moving the hand's joints
or mesh in the model does not fix it: the `Toward` aims turn the forearm back at the
wrist joint (only its length gets through) and the hand at `middle_01`, and a mesh
moved off its joints has its fingers bent about the wrong points (tried on the
oldschoolsjk models, 3 December 2026). `RigModel::grip_hilt`
([rig_grip.rs](../crates/sjk-viewer/src/rig_grip.rs)) fits the rig's own arm after
the pose, whenever the driver's left wrist is on the hilt (within 3.5 units of its
line, fading out by 5; 2 to 8 units along it from the right hand's bolt, fading out
by 1 and by 10, so a hand sliding past either end lets go smoothly): the rig's
wrist goes where the driver's sits from the hilt, carried onto the rig's right hand
as the saber is (`retarget_point`, scaled by the hand's length ratio); the shoulder,
elbow and wrist are solved to reach it (two bones, both lengths kept) and the hand
and fingers move with the wrist without turning. The elbow keeps the side it bends
to; on a nearly straight arm, where that side is noise and could flip, the side the
elbow points to in the rig's bind pose decides (its bend there, or back when the bind
arm is straight), carried in the upper arm's frame so it turns and twists with the
arm. The arm joints, the hilt bolt's surface and which joints move with which part of
the arm are found once at load (`LeftGrip::new`). The fit stays out of a rig clip
(emotes) and the Ragdoll toy. The saber, on the right hand, stays where the pose put
it, and traces and hits keep the driver's pose; bolts and Force points are read from
the rig's pose (`retarget_bolt`, `retarget_point`), so those on the left arm (the
left hand's bolt, the Force effects drawn on the left arm and hand) follow the fitted hand.
The ignored lineup test writes the fitted pose as
`<pose>_rig_grip.obj` and prints the wrist and knuckles in the hilt's frame against
Kyle's. On oldschoolsjkv3 in BOTH_STAND2 the rig's wrist sat 0.4 units nearer the
hilt line and 0.45 further along than Kyle's; fitted, it is within 0.1, the middle
knuckle within 0.15. Tried in game on several models (3 December 2026), they then
held the hilt where Kyle does.

### The blade kept out of the head

The saber keeps the driver's orientation from the rig's joint, so where Kyle's blade
passes close beside his head a rig with shorter arms or a bigger or more forward head
puts it through its own. The strong (red) stance's ready pose (`BOTH_SABERSLOW_STANCE`)
holds the blade up past the right ear, 2.7 units from Kyle's head; on katsutest (arms
0.40 of its pelvis height, against 0.50 on most rigs) it passed 0.1 units from the head,
288 head vertices within a unit of it (11/12/2026, reported as on every rig model).
`RigModel::clear_head` ([rig_blade.rs](../crates/sjk-viewer/src/rig_blade.rs)) runs after
the pose and before the left hand's grip (which follows the right): each head is its
vertices thinned to one per quarter unit, the rig's those carried by its head joint or
below (dynamic chains left out) and skinned as drawn, the driver's its GLM vertices on
`cranium` or below. When the rig's blade (the hand bolt's +Z, 2 to 40 units out) is
nearer its head than both 2 units (`CLEARANCE`) and the driver's own blade is to the
driver's head, the upper arm turns about the shoulder to move the elbow across the blade,
away from the near vertices, by the difference (three rounds, 6 units at most), and the
forearm and hand slide along with the elbow without turning. The saber hangs on the bolt
bone's anchor, the rig's forearm joint for Kyle's `*r_hand` (on `rradius`), and keeps the
driver's orientation, so it slides with them and the hand stays on the hilt. (Moving the
wrist alone left the blade where it was; turning the whole arm about the shoulder took
the hand off the hilt, seen on katsutest in game, 11/12/2026.) The test checks the
wrist keeps its place in the hilt's frame. A blade further out is left alone, so the other stances do not move;
a hand the driver itself holds to its head keeps at most the driver's distance. Saber
traces and hits stay the driver's; the fit stays out of a rig clip and the Ragdoll toy.

Measured with the ignored test `saber_stances_keep_the_blade_out_of_the_head`
(`SJK_TEST_RIGS`, comma-separated, packs `zzz_sjk-model-<name>.pk3` or
`rig_<name>.pk3`), nearest head vertex to the blade over each animation, before and
after: in `BOTH_SABERSLOW_STANCE`, katsutest 0.12 to 1.97, foshinsjk 0.14 to 1.55,
katsusjk 1.08 to 1.85, sanjigato_xmas 1.32 to 1.92, emisjkv2 1.64 to 1.96 (Kyle 2.71);
in the red attack `BOTH_ATTACK3`, shirokosjk 0.31 to 1.96, foshinsjk 0.13 to 1.97. In
`BOTH_STAND2`, `BOTH_SABERFAST_STANCE`, `BOTH_A3__L__R`, `BOTH_STAND1`, `BOTH_STAND9`,
`BOTH_MELEE1` and `BOTH_ENGAGETAUNT` no frame moved on any of the seven rigs.
`BOTH_GESTURE1`, a hand brought to the face, moves the arm in a few frames on each rig,
by at most 4 units. Tried in game (11/12/2026) on katsutest and nine other rig models: the
red stance holds the blade clear of the head, hats, halos and ears included, the hand on the
hilt. The red attacks can still pass the blade through a big head (anime and chibi
proportions): the push moves only the arm, at most 6 units, and the swing's blade sweeps
across the face, so keeping it out would need the swing itself changed.

### Seated hands on the thighs and the ground

A seated pose rests the driver's hands on its thighs (`BOTH_STAND5TOSIT3`, JA+'s
`amsit2`) or leans on them behind its back (`BOTH_SIT6`, `amsit3`). A rig copies the
turns, not the touch: a longer torso, shorter arms or baggy trousers leave its hands in
the air over the knees or the floor. `HandRest`
([rig_rest.rs](../crates/sjk-viewer/src/rig_rest.rs)) puts them back, in `pose_after`
after the feet are planted and before the dynamic chains. It works while the driver sits:
its pelvis under 0.7 of its standing height (fading out by 0.85) and its torso upright (a
body lying down is left alone). No animation is named.
It also has to hold still, its wrists and ankles slower than 6 units a second against its
pelvis (fading out by 15), and the hands ease to their rest (0.15 s) and off it (0.08 s):
flips, falls, crouched walks and swings pass a hand by the thigh or the ground for a few
frames, and fitted there the wrist jumped up to 10 units in a frame (20/12/2026).

- **A hand on its own thigh** (the nearest of its vertices within 1.5 units of the
  thigh's surface, fading out by 3) goes as far along the rig's thigh, its palm as far off
  the surface as the driver's (0.5 units at most) and on the same side, or nearer the top
  of a lying thigh: thicker legs close the gap the driver's hand hangs into. The surface is
  measured at load, the furthest vertex from the bone in each of 6 rings by 12 sectors, so a
  hand lies on the trousers.
- **A hand on the ground** (its lowest point within 3 units of the soles, fading out by
  5) goes down, or up, until its palm is as high as the driver's: matching the lowest
  point left a paw standing on its claws. When the shoulders stand too high for the arms
  to reach, the torso first leans further the way it leans, over its three spine joints and
  by 29 degrees at most, the neck turning back so the head stays level; a hand still too far
  out comes in under the shoulder.
- **Fingers** that the driver's curl pushes into the floor or the thigh open towards
  straight, each as a whole and only as far as it needs: turned bone by bone, long nails
  (shirokosjkblack) kinked them sideways.

A vertex further from its bone than the palm is long is no part of the hand: a glow card
hung on the wrist (oldschoolsjk) held the hands off the floor with bent elbows.

The shoulder, elbow and wrist are solved as for the hilt; the hand keeps its turn. A saber
hangs on the forearm's joint, which turns away from the hand, so `retarget_bolt` moves the
hand bolts by what the wrist went further than that joint (`HandRest::held`). The fit stays
out of a rig clip. Traces and hits keep the driver's pose.

Measured with the ignored test `seated_hands_rest_where_the_drivers_do` (20/12/2026) on 28
installed rigs, every animation played at 8 ms a pose: in `BOTH_SIT6` the hands' lowest
points end 0.3 to 2.6 units over the soles (Kyle's 1.4 and 2.5), where they were from 4.3
under to 6.7 over; the fit never moves a wrist more than 0.8 units in a pose, nor the hilt
in the hand by 0.05. Other held poses it touches: kneeling (`BOTH_KNEES1`), riding
(`BOTH_VT_WALK_REV`), `BOTH_FORCE_PROTECT`.

### Code map

| Step | Where |
| --- | --- |
| Folder with `sjk_rig.cfg` found, driver loaded instead of the folder's GLM | `load_player_appearance` in [player_assets.rs](../crates/sjk-viewer/src/player_assets.rs) |
| Variant manifests (`sjk_rig_<variant>.cfg`) | `manifest` and `variant_manifest` in [rig_model.rs](../crates/sjk-viewer/src/rig_model.rs), `rig_variants` in [character_catalog.rs](../crates/sjk-client/src/character_catalog.rs) |
| glTF read (skin, joints, primitives, images) | [gltf.rs](../crates/sjk-model/src/gltf.rs) |
| Manifest, presets, fit (axes, scale, alignments, anchors), pose, CPU skin | [rig_model.rs](../crates/sjk-viewer/src/rig_model.rs), tests in `rig_model_tests.rs` |
| Rig surfaces put in the shared vertex buffer | `append_rig_mesh` in [actor_load.rs](../crates/sjk-viewer/src/actor_load.rs) |
| Per-frame pose and palette upload (GPU and CPU paths) | [actor_pose_steps.rs](../crates/sjk-viewer/src/actor_pose_steps.rs), `rig_skin_records` in [gpu_skinning.rs](../crates/sjk-viewer/src/gpu_skinning.rs) |
| Eyes on the look target | `Eyes` and `turn` in [rig_eyes.rs](../crates/sjk-viewer/src/rig_eyes.rs), `look_point` and `Scratch::look_at` in [rig_model.rs](../crates/sjk-viewer/src/rig_model.rs), [actor_pose_steps.rs](../crates/sjk-viewer/src/actor_pose_steps.rs) |
| Dynamic joints (tails, capes), their settings and body capsules | `Settings`, `Capsule`, `Chains`, `simulate` and `on_the_ground` in [rig_dynamics.rs](../crates/sjk-viewer/src/rig_dynamics.rs), `ground_under` in [actor_pose_steps.rs](../crates/sjk-viewer/src/actor_pose_steps.rs), `ground_plane` and `Scratch::stand_on` in [rig_model.rs](../crates/sjk-viewer/src/rig_model.rs), `dynamic_settings` and `body_capsules` in [rig_model.rs](../crates/sjk-viewer/src/rig_model.rs), `RigModel::pose_after` |
| Cloth sheets | `Fabric`, `Sheet` in [rig_sheet.rs](../crates/sjk-viewer/src/rig_sheet.rs), `Chains::sew` in [rig_dynamics.rs](../crates/sjk-viewer/src/rig_dynamics.rs), `cloth` in [rig_model.rs](../crates/sjk-viewer/src/rig_model.rs) |
| Feet planted on the driver's ground | `Feet`, `Soles`, `sole`, `RigModel::with_feet`, `with_soles` and `planted` in [rig_model.rs](../crates/sjk-viewer/src/rig_model.rs), the ignored tests `feet_against_the_driver` and `walk_against_the_driver` |
| Outlines: lines, shells, their shader | `parse`, `shells` and `mount` in [rig_outline.rs](../crates/sjk-viewer/src/rig_outline.rs), `RigModel::load`, the vertex colour in `rig_gpu_vertex` ([actor_load.rs](../crates/sjk-viewer/src/actor_load.rs)) |
| Left hand put on a two-handed hilt | `LeftGrip` in [rig_grip.rs](../crates/sjk-viewer/src/rig_grip.rs), `RigModel::grip_hilt`, called after the pose in [actor_pose_steps.rs](../crates/sjk-viewer/src/actor_pose_steps.rs); the ignored test `lineup_beside_a_stock_model` |
| Seated hands on the thighs or the ground | `HandRest` in [rig_rest.rs](../crates/sjk-viewer/src/rig_rest.rs), applied in `RigModel::pose_after`; the ignored test `seated_hands_rest_where_the_drivers_do` |
| Saber blade kept out of the head | `HeadClearance` in [rig_blade.rs](../crates/sjk-viewer/src/rig_blade.rs), `RigModel::clear_head`, called before `grip_hilt` in [actor_pose_steps.rs](../crates/sjk-viewer/src/actor_pose_steps.rs); the ignored test `saber_stances_keep_the_blade_out_of_the_head` |
| Bolts and Force points moved onto the rig | `PlayerPreview::bolt`, `RigModel::retarget_bolt` and `retarget_point`, [force_bones.rs](../crates/sjk-viewer/src/force_bones.rs) |
| Dismemberment skipped, JoF first-person body off | [dismember.rs](../crates/sjk-viewer/src/dismember.rs), [actor_world_submission.rs](../crates/sjk-viewer/src/actor_world_submission.rs) |
| Clips (emotes): read, converted, sampled, blended | [rig_clips.rs](../crates/sjk-viewer/src/rig_clips.rs), `RigModel::pose` and `play`, `emotes::playing` in [emotes.rs](../crates/sjk-viewer/src/emotes.rs) |
| Body fit: limbs out of wider stock bodies | `Body`, `push`, `fit_limb` in [rig_body.rs](../crates/sjk-viewer/src/rig_body.rs), `Fit` in [rig_stock.rs](../crates/sjk-viewer/src/rig_stock.rs) |
| Clips played on stock GLM models (the bone map in reverse) | `StockEmotes` in [rig_stock.rs](../crates/sjk-viewer/src/rig_stock.rs), `stock_emotes` in [player_assets.rs](../crates/sjk-viewer/src/player_assets.rs), [actor_pose_steps.rs](../crates/sjk-viewer/src/actor_pose_steps.rs) |
| Blender export | [scripts/blender/sjk_rig_export](../scripts/blender/sjk_rig_export/__init__.py) |

Units and axes are converted at load: glTF metres with +Y up and +Z front become the
GLA's model space (+Z up, -Y front, as a Blender export of a model facing -Y). The
scale fits the rig's pelvis height to the driver's (`scale auto`).

## The manifest: `sjk_rig.cfg`

A model folder (`models/players/<name>/`) with `sjk_rig.cfg` is a rig model; `/model
<name>` picks it like any other. One `key value` per line, `//` comments:

| Line | Meaning | Default |
| --- | --- | --- |
| `model <file>` | the glTF, relative to the folder: `.gltf` with its `.bin` and images, or `.glb` | `model.gltf`, else `model.glb` |
| `driver <folder>` | the stock model whose skeleton drives the rig | `models/players/kyle` |
| `preset <name>` | the bone map to start from ([`PRESETS`](../crates/sjk-viewer/src/rig_model.rs)) | `mannequin` |
| `scale <n>` or `scale auto` | game units per glTF metre | `auto` |
| `lift <units>` | raise (negative: lower) the planted rig by hand | `0` |
| `eyes <joint> [<joint> ...]` | these joints look at the player's look target (see [Eyes](#eyes)) | none |
| `roundlight <material> [<share>]` | that glTF material is lit as if round, its normals turned by the share (0 to 1) out from its middle (see [Round light](#round-light-anime-faces)) | none; share 0.7 |
| `outline <width> [#rrggbb]`, `outline <material> <width> [#rrggbb]`, `outline <material> none` | a toon outline round every surface, or one glTF material's own, width in game units (see [Outlines](#outlines)) | none; black |
| `layer <joint> over <joint> [within <units>]` | the first's chain stays on its side of the second's, one line per column of a sheet, and with `within` no more than that further from it than at rest (see [Dynamic joints](#dynamic-joints-tails-capes)) | none |
| `dynamic <joint> [gravity] [gravity <n>] [wag <units>] [stiffness <n>] [damping <n>] [limit <degrees>] [clearance <units>] [drag <n>] [arms] [hands] [head] [breeze <units>] [shape] [thickness <units>] [skip <bone>...] [keepside <bone>...] [drape] [taper <ratio>] [inertia <share>] [vary <share>] [float] [noground] [nocollide]` | the joints under it move on their own (spring, wag, gravity in units per second squared), kept out of the body unless `nocollide` (but for the parts after `skip`, and out the side they lie on at rest of the parts after `keepside`, a push carrying the chain below along without turning it with `drape`) and off the ground unless `noground`, the arms too with `arms`, the hands with `hands` and the head with `head`, trailing behind the player's movement with `drag`, swinging on as the player starts, stops, lands or turns with `inertia`, blown by a gusting breeze with `breeze`, floating in water with `float`, keeping their modelled curve as they hang with `shape`, one line per chain (see [Dynamic joints](#dynamic-joints-tails-capes)) | none; gravity 1600, wag 2.5, stiffness 70, damping 7, no limit, clearance 0, drag 0, no arms, no hands, no head, breeze 0, no shape, taper 1, inertia 0, vary 0, no float |
| `cloth <joint> <joint>... [gravity <n>] [drag <n>] [inertia <share>] [damping <n>] [breeze <n>] [ripple <share>] [bend <n>] [hold <n>]` | the chains under these `dynamic` joints, edge to edge, move as one sheet (see [Cloth sheets](#cloth-sheets-capes)) | none |
| `map <joint> <bone>` | the joint follows the JKA bone, bind orientation kept | |
| `map <joint> <bone> <joint end> <bone end>` | ... aimed along the bone | |
| `map <joint> <bone> as <other joint>` | ... with another joint's alignment (finger chains) | |

`map` lines replace the preset's entry for that joint or add one.

A client rejects the whole manifest over a line or option it does not know, so on an older
client a rig model using a newer one (`limit`, `clearance`, `layer`, `drag`, `arms`, `head`, `breeze`, `eyes`, `shape`, `thickness`, `skip`, `keepside`, `drape`, `noground`, `within`, `roundlight`, `taper`, `hands`, `outline`, `inertia`, `vary`, `float`, `cloth`) does not load at all,
rather than dropping that line.

### Variants

A rig model can have other looks, as a stock model has skins (05/11/2026): beside
`sjk_rig.cfg`, each `sjk_rig_<variant>.cfg` is a whole manifest of its own (usually
naming its own glTF, `model model_<variant>.gltf`, and its own `dynamic` lines), worn
as `/model <name>/<variant>`. `sjk_rig.cfg` is the `default` variant and still what
makes the folder a rig model; a variant without a manifest of its own looks like the
default, as an unknown skin of a stock model does. The character grid lists each
variant with an `icon_<variant>` picture (`rig_variants` in
[character_catalog.rs](../crates/sjk-client/src/character_catalog.rs)). First use:
`solfox5/cloth`, the OG Solfox's hood, cape and loincloth on chains over the default
body.

### Presets

- `mannequin`: Unreal Engine mannequin names (`pelvis`, `spine_01`..`spine_05`,
  `neck_01`, `neck_02`, `head`, `clavicle_l`, `upperarm_l`, `lowerarm_l`, `hand_l`,
  `thumb_01_l`..`pinky_03_l`, `thigh_l`, `calf_l`, `foot_l`, and `_r`). Five spine
  joints share JKA's three; JKA's two-joint finger groups (thumb `d1`, index and
  middle `d2`, ring and pinky `d4`) drive all three joints of each finger. Clavicles
  are left to the spine.

Another skeleton naming is a new preset entry, not code elsewhere.

## The glTF

Read by [gltf.rs](../crates/sjk-model/src/gltf.rs): the first skin, its joints'
bind poses from the inverse bind matrices, and the triangle primitives of the meshes
that skin deforms; up to eight influences, of which the strongest four are kept.
Triangles are turned to the game's winding at load (glTF fronts are
counter-clockwise, the game's default `cull front` keeps clockwise ones; unturned,
the inside of the far side shows through). Each primitive's base colour texture
becomes its shader (the image's path, so a
`.shader` script of that name can override it); a primitive without one is drawn
`*white`. Not read: animations, morph targets (shape keys), normal and PBR maps,
images embedded in a buffer, data URIs.

## From Blender: the SJK Rig Model Export add-on

[scripts/blender/sjk_rig_export](../scripts/blender/sjk_rig_export/__init__.py) is a
Blender extension (4.2 or later) that writes a model, and the emotes picked for it,
in one click.

- **Install:** zip the folder's two files (`__init__.py`, `blender_manifest.toml`),
  then Edit > Preferences > Get Extensions > Install from Disk. The preferences take
  the GameData folder; left empty, the usual Steam and retail places are tried.
- **Use:** 3D view sidebar (N), SJK tab. Pick the armature; the panel counts the
  bone map's joints it has (`pelvis` and `hand_r` are required) and the meshes it
  deforms, and lists the actions that animate it. Tick the actions to bring as
  emotes (the round arrow beside one makes it loop), name the model and press Export
  to SJK.
- **What it writes:** by default one file, `<GameData>/base/rig_<name>.pk3`, holding
  `models/players/<name>/` (`model.gltf`, `model.bin`, the colour images,
  `sjk_rig.cfg`) and `emotes/<id>.emote` for each ticked action (the id is the
  emote's name, `Dance Moves` giving `dance_moves`, else `<name>_<action>`; two models
  in one pack should not give two emotes one name); deleting
  that file removes everything. "One .pk3 file" off writes the same as loose folders
  under `base`. "Pack name" (empty: `rig_<name>`) lets several models share one pack:
  an export replaces only its own model's files there (its folder, and the emote
  files, sounds and pictures of the animations its old glTF held, each an emote id),
  and warns when another pack in `base` also holds the model. An existing `sjk_rig.cfg` (in the pk3 or the folder) is kept, so `map`
  lines added by hand survive a re-export; a checkbox rewrites it. glTF Separate, +Y
  up, skins on, the armature's rest position, no shape keys, four influences. Other
  modifiers are not applied, except Mask modifiers shown in the viewport (geometry
  masked out is left out). Shape keys are dropped but their current mix is kept in
  the mesh: a key switched on (a top fitted over the chest, stockings fitted into
  shoes) stays; before 15/10/2026 the export fell back to the basis shape and such
  clothes showed the body through.
- **Character icon:** a picture (`.png`, `.jpg`, `.tga`) packed as
  `models/players/<name>/icon_default.<ext>`, which puts the model in the character
  grid as `<name>/default` (`character_catalog.rs` lists a folder holding
  `sjk_rig.cfg` once it has that icon).
- **Following meshes:** a mesh rigged to another armature whose bone follows one of
  this armature's (a Child Of or Copy Transforms constraint, as a tail or a cape from
  an Unreal export is set up) goes with the model: a temporary copy of the armature
  is exported in its place, with the other armature's bones added under the bone it
  follows where they stand on the rest pose, and the mesh as it stands there with its
  own weights. The other armature's root bones are written as `dynamic` lines
  (replaced at each export, keeping the options written on them by hand, such as
  `wag 0`, since add-on 1.10.0; a `dynamic` line naming one of the armature's own
  bones, such as a tail added by hand, is kept as it is), so the game moves them on
  their own, with the panel's Tail gravity (written when it is not the game's 1600).
  The panel counts them.
- **Height adjustment:** written as the manifest's `lift` line (0 removes it), the
  one manifest line the add-on changes in a kept manifest.
- **Variant** (add-on 1.12.0): empty for the model's main look; a name exports a
  [variant](#variants) of the same model instead, as `model_<variant>.gltf` (and
  `.bin`), `icon_<variant>` and `sjk_rig_<variant>.cfg`. An export of a variant
  replaces only those files (and the emote files of its glTF's animations); an export
  of the default leaves every variant's files and the pictures their glTFs use.
- **Emote settings:** each ticked action takes a sound (`.wav` or `.mp3`, packed as
  `sound/emotes/<id>.<ext>`); "Animation frame rate" (0 is the scene's; 30 for
  animations from Unreal games) sets the clip's speed; "Keep playing while moving"
  (on) writes `moving`; "Emotes stay on this computer" (off) writes `local`. Each
  takes a name (what the game and the wheel call it; empty: the action's name) and an
  icon (a picture, packed as `gfx/emotes/<id>.<ext>` and named by the file's `icon`,
  shown on the quick wheel).
- **Emotes:** the exporter's own animation export is not used (its NLA mode exports
  every track, muted ones too, and its action filter only exists once its file
  browser has opened). The add-on plays each ticked action alone (NLA off), samples
  its animated bones at every frame and appends them to the glTF: a joint node's
  transform is its rest (as the exporter wrote it) times the pose bone's basis,
  which holds because the exporter keeps child bones in Blender's bone space and
  puts the Y-up turn on the root bone's rest. Times come from the scene's frame
  rate the setting gives.
- **Materials:** each becomes a plain Principled BSDF with the image its base colour
  most likely comes from: an image node labelled `SJK` (unconnected is fine: the way
  to hand the game a baked texture, such as a colour with its tints applied or with
  the alpha of another image, without changing the Blender look), else the nearest image upstream of the Principled BSDF's Base
  Color, through the nodes between (Ambient Occlusion, Mix, Hue/Saturation; their
  tint is not carried over), else an image node feeding a socket named Base Color,
  Diffuse or Albedo, else one labelled so, else an image named `_D`, `_BaseColor`,
  `_Albedo`..., else the first sRGB image. A material with none gets a 4x4 image of
  its colour (Principled Base Color, else viewport colour, alpha included) named
  `<material>_color.png`; before 15/10/2026 it was drawn `*white` (black glasses
  frames came out white). Transparency, glow and two-sided cards are not read from
  Blender: a `shaders/<name>.shader` in the pack, its entries named after the
  textures (`models/players/<name>/<image>` without the extension), adds them, and
  re-exports keep it. Before the upstream walk (15/10/2026) an image behind an AO node lost to
  the first sRGB image, which on a hair material was the cyan alpha variant.
- **The blend file is untouched:** the meshes and materials exported are temporary
  copies, removed afterwards; the pose mode, selection, active action, NLA switch and
  frame come back as they were. The only things kept are the action's emote settings
  (`sjk_emote`, `sjk_emote_loop`, `sjk_emote_sound`, `sjk_emote_name`,
  `sjk_emote_icon`) and the scene's panel settings.
- **From a script:** `bpy.ops.sjk.export_rig_model("EXEC_DEFAULT")` exports the
  scene's settings; Blender in the background (`blender -b file.blend --python ...`)
  works, without the add-on's preferences (GameData is then guessed).

By hand instead: glTF Separate (`.gltf` + `.bin` + textures), +Y up, skinning on,
animations and shape keys off, the armature in its rest pose, each material a
Principled BSDF whose Base Color is an Image Texture.

Use it with your own files on your own disk. SJK never uploads, hosts or passes on
models taken from other games ([the rule](../AGENTS.md#verification-and-scope)).

### Edit while the game runs: `rig_reload`

Export, then type `rig_reload` in the game's console: every player wearing a rig model
loads it again from the new files, without a restart or a map load.

- **The pack swap.** The game keeps every mounted PK3 open, so a plain overwrite fails
  on Windows. The game opens them with delete sharing (Rust's default), and the add-on
  (1.11) renames the new pack over the old one with POSIX semantics
  (`SetFileInformationByHandle`, `FILE_RENAME_FLAG_POSIX_SEMANTICS`; Windows 10 1809+,
  NTFS) when `os.replace` is refused. The game reads its old copy until it mounts again.
- **The reload** ([rig_reload.rs](../crates/sjk-viewer/src/rig_reload.rs)): mounts the
  map's own selection again on a worker (as a map load does, `session_content`), makes
  it the world's file system, forgets the clip lenders `rig_model::SOURCES` keeps and
  the actor material lists matched by name (`ClientInfoWatch::appended`), drops the
  uploaded GPU textures made from the rig models' files (below), and sends each player
  wearing a rig model (in the new files or the old) through the mid-match model change
  path again (`ClientInfoWatch::reload` lets an unchanged appearance load anyway).
- **Textures.** The world's forge keeps each uploaded texture under the names of the
  files it is made from (`Forge::texture_cache`, `load_stage_images`), never their
  content, so until 08/11/2026 a texture re-exported under the same name (solfox5's
  `cloth.png`) drew its old pixels on the new geometry until a restart. Now
  `rig_reload::stale_texture` picks every uploaded texture one of whose files lies in a
  reloaded rig folder, or is served by the pack holding that folder's `sjk_rig.cfg` (in
  the new files or the old), and `Runtime::forget_textures` drops it; the reload then
  decodes it from the new pack (the decoded image cache keys by mount, so it reads the
  new bytes) and uploads it again. That covers glTF images, shader stages mapping
  them (`models/players/solfox5/cloth` in `shaders/solfox5.shader`) and their normal
  maps. Materials already built keep their own copy; nothing else reloads.
- **Not read again:** the map, its sounds and the shader scripts (a new or changed
  shader script needs the next map; the images an unchanged script maps are read
  again); the menus' character grid follows (the catalogue refresh `fs_restart`
  does); the menu stage keeps the model it built until it builds one again. Body
  copies already in the corpse pool keep the old model until the next map.
- **Check:** the world shot `rig_reload_reads_a_replaced_pack_without_a_map_load`
  (`SJK_TEST_DEMO`, `SJK_TEST_RIG`, `JKA_GAME_DATA`) dresses a demo's players in the rig
  model, swaps its pack for a copy at half the scale in a GameData of hard links and
  checks the players wear the new copy after `rig_reload`. The unit test
  `rig_reload::tests::textures_of_the_reloaded_packs_are_read_again` checks which
  texture keys are dropped.

## Limits

- Dismemberment is off for rig models: their glTF has none of the driver surfaces a
  cut hides and shows.
- In first person, JoF's body view (the saber arm drawn) does not show a rig model's
  body: it is one surface, with no head to hide. The classic first person applies.
- The menus' stage (the loading screen, Character, Collection) shows a rig model
  posed from its driver in the stance, but plays no emotes. The character grid lists
  a rig model with an `icon_default` picture under "High quality", and picking it
  wears it.
- Only the player sees it: other players see the rig model only when they have the
  same folder; otherwise they see their own fallback for an unknown model, as for any
  custom model.
- The body fit reads each body as ellipsoids round the trunk bones and thighs: a cape,
  a backpack or big shoulder pads are not in it, and armour pieces passing through each
  other are the model's own skinning, which no fit changes.
- On a stock model an emote moves only the bones the bone map names: JKA has no
  third finger joint, twist bones or face bones in the map, so those parts follow
  their parent. Its feet are not planted (the pelvis stands on the driver's ankle
  height), so a stock model whose legs bend unlike the rig's can stand a little into
  or above the floor during a dance.
- Feet are planted vertically only: with legs of other proportions they can slide a
  little sideways, and a foot can stand slightly into or above a slope (no foot
  IK).
- The add-on's export of a 177-joint mannequin character matched a hand export
  (joints, primitives, images) and rendered in the world shot below (14/10/2026).
- First tried in the game by Sol on 14/10/2026: drawn and animated; the faces
  showed through (winding) and the saber missed the hand, both fixed the same day.

## Pitfalls

What went wrong or nearly did, so the next change does not repeat it:

- **Winding.** glTF fronts are counter-clockwise, the game's clockwise. Unturned, the
  model looked see-through (the inside of the far side drawn). Fixed by swapping two
  indices per triangle at load; a test pins it.
- **Bolts stay on the driver.** Anything read through `surface_bolt_matrix` on the
  driver GLM lands where Kyle's bones are: the saber floated beside the paw. Player
  bolts go through `PlayerPreview::bolt`; a new player bolt use must too. The menu
  stage poses the rig before reading its hand bolts (`menu_stage::pose_rig`).
- **What the driver's matrices are.** The per-bone matrices are skinning matrices
  (posed times inverse base pose, the matrix that moves a base-pose vertex); a bone's
  posed position is that matrix applied to its base-pose translation.
- **JKA's vertical offset.** A GLA frame's pose sits about 27 units below the base
  pose (the entity origin is mid-body). The engine needs nothing for it (the rig
  follows the pelvis exactly as Kyle does), but an offline preview in Blender must
  measure the pelvis against the standing idle or the feet sink.
- **Axes.** glTF is +Y up, +Z front; the GLA +Z up, -Y front; a Blender export of a
  model facing -Y lines up. A model facing another way needs turning before export.
- **Sinking feet.** Matching pelvis heights is not matching legs: a model sank about
  3 units until the feet were planted on the driver's every frame (measure with the
  ignored test `feet_against_the_driver`, JKA_GAME_DATA and SJK_TEST_RIG).
- **Scale.** `scale auto` divides the driver's pelvis height by the rig's; a rig whose
  pelvis joint sits at the origin needs `scale <n>`. Match a hand-set scale on the
  shoulders and neck against a stock model in the lineup (below), not on leg joints: a
  digitigrade leg's `foot` joint is a raised heel, not an ankle, and matching the
  pelvis-to-ankle length made a fox 10 units too tall (05/11/2026).
- **AI-made tails.** A generated mesh can weight its tail to one thigh, and a tail
  picked by "far enough behind the body" misses the strip on its front, which keeps
  those thigh weights: in crouches and runs it stretches a fan from the thigh to the
  tail. Pick the whole tube below the root (slice the mesh to see where it leaves the
  body) and fade the body round the root onto the pelvis.
- **Emotes cleared outside a server.** The per-frame emote hook used to empty the
  active emotes whenever no live server was joined, so nothing played in a demo or a
  world shot; demos now keep theirs.
- **Exporter animation modes.** Blender's glTF exporter in NLA mode exports every
  track (muted ones too); the add-on samples actions itself instead.
- **Several joints on one bone** (`spine_01` and `spine_02` both on `lower_lumbar`):
  fine for posing; for bolts, a bone's first map entry is its anchor.

## Recipes

### Rerun the checks

```sh
# Rig and glTF unit tests (sjk-viewer has no lib target, hence --bins):
cargo test -p sjk-viewer --bins rig_model
cargo test -p sjk-model gltf
# Off-screen render of a rig model on a recorded game; 12 close-ups in
# target/world-shots/rig_model_orbit.png:
JKA_GAME_DATA=<GameData> SJK_TEST_DEMO=<demo.dm_26> SJK_TEST_RIG=<model folder name> \
  cargo test -p sjk-viewer --bins rig_model_on_a_demo -- --ignored --nocapture --test-threads=1
# rig_reload on a demo (the pack replaced by a half-scale copy; before/after in
# target/world-shots/rig_reload.png):
#   cargo test -p sjk-viewer --bins rig_reload_reads -- --ignored --nocapture
# SJK_TEST_VARIANT=<variant> wears one of the model's variants (sjk_rig_<variant>.cfg)
# in this render, the lineup and the feet test.
# The same with an emote of the installed catalogue playing (a rig clip); 12 shots
# about a third of a second apart in target/world-shots/rig_model_emote.png:
#   add SJK_TEST_EMOTE=<emote id>
# A rig model beside a stock one in the same _humanoid frames (base, stands, walk,
# run, crouch, jump, a saber stance) as the game poses them: OBJ pairs in
# SJK_TEST_OUT (default target/rig-lineup), extents and joint-vs-bone places printed,
# to compare size and proportions or find stretched faces:
JKA_GAME_DATA=<GameData> SJK_TEST_RIG=<model folder name> SJK_TEST_STOCK=<stock folder> \
  cargo test -p sjk-viewer --bins lineup_beside_a_stock_model -- --ignored --nocapture
# The saber blade against the head in the saber stances (and a few other animations),
# Kyle against installed rig models, before and after RigModel::clear_head:
JKA_GAME_DATA=<GameData> SJK_TEST_RIGS=<name>,<name> \
  cargo test --release -p sjk-viewer --bins saber_stances_keep_the_blade_out_of_the_head -- --ignored --nocapture
# Host cost of animating a demo's players (release build for real numbers):
JKA_GAME_DATA=<GameData> SJK_TEST_DEMO=<demo.dm_26> \
  cargo test --release -p sjk-viewer --bins animation_cost_on_a_demo -- --ignored --nocapture
```

The render puts the rig on the first other player of the demo's first snapshot,
through the mid-match model change path. Look at the head and chest (nothing
see-through) and the right hand (the hilt in it).

### Support another skeleton naming

1. Add a function returning its `MapEntry` list and a `PRESETS` line in
   [rig_model.rs](../crates/sjk-viewer/src/rig_model.rs) (see `mannequin()`): each
   mapped joint names its JKA bone and, where it has a child to aim along, the
   `toward` pair; finger chains use `Align::As` for their second and third joints.
2. Add the same joints to `PRESET_JOINTS` and `PRESET_ITEMS` in the add-on (only
   used to tell the user whether a skeleton fits; keep the two in step).
3. Check it in Blender beside posed Kyle (next recipe), then in a world shot.

JKA's bone names and base poses: the `gla_dump` example below writes them.

### Preview a bone map in Blender

1. Dump some animations:
   `cargo run -p sjk-model --example gla_dump -- <_humanoid.gla> <animation.cfg> jka_anims.json BOTH_STAND1 BOTH_RUN1 BOTH_A2_T__B_`
   (the GLA and `animation.cfg` come out of the retail `assets1.pk3`, never into git).
2. Optional reference, posed Kyle as OBJ files to import beside the rig:
   `cargo run -p sjk-model --example glm_pose_obj -- <model.glm> <_humanoid.gla> <animation.cfg> <model_default.skin> <out dir> BOTH_STAND1:0 BOTH_RUN1:5`.
3. In Blender, make the rig's armature active, open
   [jka_retarget_preview.py](../scripts/blender/jka_retarget_preview.py) in the text
   editor, set `JSON`, edit `MAP` if the naming is not the mannequin's, run it, then
   call `run()`: each animation becomes a `JKA_<name>` action on the armature.
4. Compare the poses with Kyle's OBJs. The script's map mirrors `mannequin()`.

### Make a test model

With the add-on (above), from any rigged character you have the rights to. Keep test
models local: never commit them, attach them to issues or post them (the rule in
[AGENTS.md](../AGENTS.md#verification-and-scope)). Then in the game `/model <name>`,
third person, and the debug panel's `[rig-models]` checks.

## Emotes: the rig's own clips

Built 14/10/2026 on the [emotes path](hub-chat.md#emotes-in-the-client): a rig model
plays its glTF's animations on its own skeleton.

- [gltf.rs](../crates/sjk-model/src/gltf.rs) reads each animation's translation,
  rotation and scale channels that target skin joints (linear and step; cubic
  splines keep their key values), and every joint's rest transform (its node's own).
- [rig_clips.rs](../crates/sjk-viewer/src/rig_clips.rs) turns them into clips in the
  game's axes and units at load, samples a joint's local transform at a time (rest
  where a channel is missing) and fades: 0.25 s in from the driver's pose, 0.25 s out
  before the emote ends; a loop wraps.
- `RigModel::pose` poses the retargeted skeleton, then the clip's (each joint under
  its parent, a root joint under what its parent nodes add, `Joint::above`), shifted
  by how far the driver's current animation lowers the pelvis from its base pose
  (the GLA's offset), and blends the two per joint.
- An emote file names its clip: `{"name": "Dance Moves", "clip": "dance_moves",
  "length_ms": 3400, "local": true}`. `emotes::playing(slot)` gives the pose step the
  clip, its time and what is left; a player whose model lacks the clip keeps the
  driver's pose.
- **Shared between models** (14/10/2026): an emote file's `rig` names the model folder
  its clip is in (the add-on writes it). When a rig model loads, it borrows the
  installed emotes' clips made on other models (`RigModel::borrow_clips`): the source
  model is read without its meshes (kept for the session, `SOURCES`) and its clip is
  played as it is, each joint turned onto this skeleton as it is posed
  (`RigModel::lent_pose`, 8 µs a frame for a player who plays one). Until 22/12/2026
  each clip was baked onto each model that loaded and kept twice: 72 emotes made 170 to
  200 MiB of every different rig model on a server, and a model's load waited 0.15 to
  1.8 s for them. Played from the source, a joint is at most 0.1 unit (a toe, between
  two keys) from where the baked clip had it (`borrowed_clips_of_installed_rigs`).
  Joints are found by name, so it works between skeletons of one naming, as Unreal
  mannequin characters (male, female, other builds) share. Each found joint turns from
  its own bind pose as the source's turns from the source's, in model space (so bone
  rolls may differ, bind postures should match: A-pose with A-pose); it keeps its own
  bone length, except the root and the joint under it (Unreal's root and pelvis), which
  move as the source's do. Joints the source lacks (a tail, extra hair) follow their
  parent. A rig that has fewer than 60% of the joints a clip moves does not borrow it
  (logged). Checked by unit tests and world shots of each test model playing the other's
  emote (14/10/2026). Stock (GLM) models play them too, through the bone map in reverse
  ([below](#emotes-on-stock-models)).
- Other SJK players on the server see an emote through the hub, which relays only
  its id: their client plays it when it has the same emote and model (each player's
  own files; SJK passes none on). `local` emotes play on this client only and are
  never sent. Either way `sjkemote` starts the player's own at once, and the hub's
  echo of it is not started again.
- `sound` plays on the player (JKA's music channel, so it cuts no voice or swing)
  and is stopped when the emote is cut short (replaced, stopped, the player leaving);
  one that runs its length lets the sound finish. Another player's follows them (the
  snapshot moves their sound source); the player's own plays in both ears, as their
  own entity is not in the snapshot to move it (until 14/10/2026 it stayed where it
  started). Settings > Sound > Emotes: Emote volume (`s_emoteVolume`, 1 by default,
  0 to 3, 1 as recorded) sets its loudness apart from the effects volume: the emote
  channel takes its own gain in the mixer, as the voices take `s_volumeVoice`, and
  each sound plays as recorded on it, so a change reaches the emotes already playing
  (until 28/10/2026 the loudness went in with each sound as it started, and a lowered
  volume was heard only once the player had walked out of earshot, KãTsumøTø's report
  #188; the bus goes up to `sjk_audio::MAX_CHANNEL_GAIN`, 4). Until
  27/10/2026 it was times `s_volume`, so a player who lowered the game's sounds could
  not make an emote loud (Rollembones's report #163); a saved value moved once to what
  it gave (times the saved `s_volume`; a profile that never saved one keeps the
  default). The boombox plays on its own channel (15, protected like the emotes'
  from voice stealing) and keeps `s_volume`. Attack ends emote
  (`cg_emoteAttackStop`, off by default) makes an attack or alt attack stop your own
  emote for everyone; Mute emotes in duels (`s_muteEmotesInDuel`, off by default,
  Groark's idea, hub report #234) puts the emote channel's gain to 0 while the viewed
  player is in a private duel or the server plays Duel or Power Duel (the rule of
  `cg_duelStockBlades`, `duel_blades::in_duel`), so the emotes already playing fall
  silent too and one still playing when the duel ends is heard again; Hide others'
  emotes (`cg_hideOthersEmotes`, off), Hidden emotes (`cg_hiddenEmotes`) and Muted
  emotes (`s_mutedEmotes`) hide other players' emotes, hide single emotes or play them
  silent on this screen ([hub chat](hub-chat.md#emotes-in-the-client)); Typing keeps emote (`cg_emoteTypingKeep`, on) keeps a typing
  player's emote until they move after; alt-tabbing out always silences an emote's
  sound ([hub chat](hub-chat.md#emotes-in-the-client)).
- The mixer has 128 voices (32 until 15/10/2026, as retail) and, when they are all
  playing, gives up the oldest sound for a new one, except an emote's: voices on the
  music channel go only when nothing else is left (`MixerConfig::protected_channel`).
  Before, a long emote track was always the oldest voice, so a busy fight cut it.
- `moving` keeps the emote going while the player runs and jumps (the clip replaces
  the whole body, so the dance slides along). `sjkemote stop`, also the quick wheel's
  Stop emote, ends it; the id `stop` is reserved and relayed like any emote. `sjkemote stop all|<player>` and `sjkemote mute <player>` end or hide other players' emotes on this screen ([hub-chat.md](hub-chat.md#emotes-in-the-client)).
  `sjkemote sync [player]` (the wheel's Sync emote) joins another player's emote in
  step, sharing its music ([hub-chat.md](hub-chat.md#emotes-in-the-client)).
- Bolts follow the clip: `retarget_bolt` reads the actor's blended pose (kept in
  `PlayerPreview::rig_pose`, posed before the bolts each frame) and carries the
  joint's change from its retargeted pose, so the saber stays in a dancing hand.
- The quick wheel's editor lists the installed emotes under Emotes (Settings > Quick
  wheel); a pick is a custom choice running `sjkemote <id>`.
- An emote ends when its length is over or the player moves 24 units. Demos keep the
  emotes started on them (none arrive from the hub there).

### Emotes on stock models

Built 15/10/2026 (Creyon, at Sol's request): a player wearing a stock model (Kyle, the
retail characters, community GLM models on `_humanoid`) plays the emotes made on rig
models, on the model's own bones ([rig_stock.rs](../crates/sjk-viewer/src/rig_stock.rs)).

- When the appearance loads (`load_player_appearance`), `StockEmotes::load` takes the
  installed emotes that name a `clip` and its `rig`, loads each source rig without its
  meshes fitted to the model's own skeleton (the same `SOURCES` cache borrowing uses)
  and keeps the ones whose bone map drives its bones. Nothing is baked: the clip is
  posed on the source rig each frame.
- Each JKA bone that a map entry names (the first one, as for bolts) takes the
  model-space turn its joint makes from its aligned bind pose: the joint's rotation
  times the inverse of `Driven::rotation`, which is `RigModel::place` read backwards.
  So an A-pose rig's dance turns JKA's arms from their base pose into the rig's.
- A mapped bone's base position is carried by the bone of its joint's nearest mapped
  ancestor in the rig, not by its GLA parent: JKA hangs the fingers and hang tags on
  the forearm (`rradius`), so a finger carried by its GLA parent stayed where the
  forearm held it while the dancing hand turned away (the broken hands of the first
  build, 15/10/2026). Every bone keeps the stock model's own lengths.
- Bones no entry names (clavicles, twist bones, face, the saber's hang tags) move
  rigidly with the bone the skeleton's own animations keep them most rigid with,
  among the mapped bones and their parent (`rigidity`: 256 of the GLA's frames,
  three points on each bone read back in each other bone's frame, the least variance
  wins; measured once per skeleton for the session). A root bone keeps the driver's
  matrix.
- The pelvis moves as the clip's pelvis moves from its bind position, times the stock
  legs' length over the rig's (pelvis height above the lower ankle, `ltalus` and
  `rtalus` against the joints mapped to them), from where the driver's pelvis is now;
  its height is measured from the driver's current lower ankle, so a crouch or a bob
  stays on the floor.
- The clip's pose fades over the driver's per bone (0.25 s in and out, as on a rig)
  and replaces the driver's matrices for drawing (GPU palette or CPU skin), bolts,
  Force points, cosmetics and the jetpack ([actor_pose_steps.rs](../crates/sjk-viewer/src/actor_pose_steps.rs)):
  the saber stays in the dancing hand. The trace LOD (saber traces) keeps the
  driver's pose, as for rig models. The server and its animation numbers are untouched.
- Other SJK players see it when they have the same emote and its source rig model
  (each player's own files), as for rig models.

Checked by the unit tests `a_stock_model_plays_a_rig_clip_on_its_own_bones`,
`a_stock_pelvis_follows_the_clips_pelvis_and_carries_its_children` and
`stock_bones_are_posed_parents_first` in `rig_model_tests.rs`, and
`a_stock_finger_stays_on_the_turning_hand` in `rig_stock_tests.rs`. The ignored test
`retail_animations_come_back_through_a_stock_emote` (`SJK_TEST_GLA`,
`SJK_TEST_ANIMATIONS`) builds a mannequin-named rig on the retail skeleton, plays
retail animations (standing, a roll, a saber attack, a back flip, a wall run) on it,
makes them its clip and plays that on the stock skeleton: every skinned bone comes
back within 3.4 units of where the animation puts it, measured from the pelvis
(15/10/2026, JA+ `_humanoid.gla`); the rest is JKA's shoulder shrug, which its
clavicle adds and the rig's spine carries here. Before the carrier fix the fingers
strayed 5.2 units and the right hang tag 5.1.

### Body fit: limbs out of wider bodies

Built 15/10/2026 (Creyon): a dance made on a slim rig and played on a wide stock model (a
heavy alien, a big coat, a turtle) put the hands and elbows where the slim body's surface
was, inside the wide one ([rig_body.rs](../crates/sjk-viewer/src/rig_body.rs)).

- Each skeleton's body is measured once from its own mesh: the stock model's GLM (first
  LOD, drawn surfaces) when its stock emotes load, the source rig's glTF in its bind pose
  when it is loaded to lend its clips (its surfaces are dropped afterwards). Each vertex
  counts for the JKA bone that moves it most (a rig vertex through its strongest joint's
  bone map entry). An ellipsoid is fitted round the vertices of each trunk bone and each
  thigh (`PARTS`: the middle 90% on each axis, so straps, holsters and capes do not widen
  it); what hangs under the arms, the shins and the neck is not trunk (`REGIONS`). Each
  forearm's and shin's thickness is the distance from its bone that 75% of its vertices
  are within (`LIMBS`).
- Each frame, after the clip's stock pose, each limb's elbow (knee), mid point and wrist
  (ankle) is measured against the parts on both skeletons: clearance from the part's
  surface along its radius, less the limb's thickness, less the base pose's own overlap
  (a mesh whose limbs lie in its ellipsoids at rest sets its own zero). A leg is not
  measured against its own thigh.
- A stock point nearer its body than the rig's is to its own, up to 2 units (`KEEP`),
  and never inside, is pushed out along the part's radius; a rig limb touching its body
  (within 1.5 units, fading out by 3) draws the stock limb onto its surface by up to 4
  units, so a hand on the hip stays on a wider hip. Further out the stock limb only has to
  stay out, so a stance (legs apart, legs crossed, arms out) keeps its shape. Per point,
  the deepest push wins; without one, the pull onto the part the rig touches.
- The pushes become an elbow and a wrist target: the upper bone turns about the
  shoulder (hip) and the lower about the new elbow (knee), both lengths kept, the elbow
  on the side it was pushed to, and every bone hung under them (fingers, hang tags, the
  saber) turns with them. Three rounds a frame, as a push out of one part can lead
  into another.

Measured 15/10/2026 with the ignored test
`body_fit_keeps_wide_models_limbs_out_of_their_bodies` (`SJK_TEST_GLA`,
`SJK_TEST_ANIMATIONS`, `SJK_TEST_SLIM` and `SJK_TEST_WIDE` naming two GLMs;
`SJK_TEST_OBJ_DIR` writes the deepest frame of each animation before and after as OBJ
files): eight JKA animations (idle, taunt, gesture, crossed-arm talk, crouch, run, roll,
sit to stand) made a slim community model's rig clip and played on four community models
with the JA+ `_humanoid.gla`. The limb points' summed depth into the body, before and
after: a turtle 10.0 to 0.6, a cat 2.0 to 0.3, a toad 9.4 to 2.0 (deepest 3.8 to 1.6
units), a thin robot 1.2 to 1.2 (deepest 1.9 to 2.6 in one animation, where the pull onto a
touched part goes a little deep). Pictures of the crossed-arm talk on the toad and the
sit-to-stand on the turtle showed the forearms come out in front of the chest and a hand
come onto the knee rather than into it, crossed legs still crossed. The depths are read
against the same ellipsoids the fit uses, so they say the fit does what it means to; the
game test says whether it looks right. Not measured: retail models (Jan, Reelo).

Speed: a clip's times come from the frame rate it is exported at. Blender scenes
are often 60 fps while Unreal animations are made at 30; the first emote played
twice too fast until the add-on's frame rate was set to 30 (its 204 frames then last
6.8 s, the length of the music it came with).

Face: joints a clip animates move, face bones included (the first test model has
29: jaw, lips, brows, eyes, ears). Shape keys (morph targets) are not read or drawn:
that needs their vertex offsets uploaded and blended before skinning in
[gpu_skinning.wgsl](../crates/sjk-viewer/src/gpu_skinning.wgsl) and the glTF's
`weights` channels.

Not done: shape key animation, root motion (a clip that walks away snaps back when
it ends).

## Checks

Unit tests in [gltf.rs](../crates/sjk-model/src/gltf.rs) and
`rig_model_tests.rs`; the world shot `world_shot::rig_model_shots::rig_model_on_a_demo`
puts the rig model `SJK_TEST_RIG` names on a player of the demo `SJK_TEST_DEMO`.
The bone map was first checked in Blender beside posed Kyle with `gla_dump`,
`glm_pose_obj` and `jka_retarget_preview.py` (recipe above).
