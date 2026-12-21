SMAA's precomputed tables, read by the anti-aliasing's blending weight pass
(crates/sjk-viewer/src/post_smaa.rs, `r_fxaa 2`).

area.bin    RG8, 160x560 texels, rows top to bottom: Textures/AreaTex.h's bytes.
search.bin  R8, 64x16 texels, rows top to bottom: Textures/SearchTex.h's bytes.

Both come unchanged from the reference implementation, github.com/iryoku/smaa
(commit 71c806a838bdd7d517df19192a20f0c61b3ca29d, 06/11/2013), by Jorge Jimenez,
Jose I. Echevarria, Belen Masia, Fernando Navarro and Diego Gutierrez, under the MIT
licence in LICENSE.txt. The headers' hexadecimal arrays were written out as raw bytes;
their scripts (Scripts/AreaTex.py, Scripts/SearchTex.py) make them again.
