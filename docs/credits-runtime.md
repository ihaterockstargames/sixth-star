# Credits of the imported runtime (exp/vnv-core)

The runtime crates of this branch (`victory-core`, `-formats`, `-gpu`, `-hle`,
`-loader`, `-pe`, `-pipeline`, `-shader` and `apps/victory`) come from
[VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA) by
trustno1-coder (commit `d4b5d51`, GPL-3.0-or-later), with the parts that were
specific to one title removed or made settings that are empty by default (see
this branch's commits). Copyright stays with each author; the code stays
GPL-3.0-or-later. The upstream history keeps every commit's author.

## The trees it is built from

As VIctory-NVIDIA's README names them:

- **[foxhound](https://github.com/readmet3xt-lab/foxhound)** by readmet3xt-lab:
  the base of VIctory-NVIDIA since 2026-11-26, and through it:
- **[VIctory](https://github.com/Marvisak/VIctory)** by Marvisak and its
  contributors: the loader, the runtime services, the Direct3D 12 back end and
  the shader recompiler.
- **[fxceless/victory-fork](https://github.com/fxceless/victory-fork)**,
  **[avatarmanz/VIctory-7900XTX](https://github.com/avatarmanz/VIctory-7900XTX)**,
  **[codec-d/cool_fox](https://github.com/codec-d/cool_fox)**,
  **[DexNom/VIctory](https://github.com/DexNom/VIctory)**,
  **[Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD)**
  and the others foxhound's README names.
- Everyone who sent pull requests to VIctory-NVIDIA before its move to the
  foxhound base; that work is in its history.
- Testing save sharing (F1 > EXPORT SAVE / IMPORT SAVE) with their own saves, in
  [discussion #520](https://github.com/trustno1-coder/VIctory-NVIDIA/discussions/520):
  [DueTonight](https://github.com/DueTonight) and
  [mikan123pro](https://github.com/mikan123pro).

## Work named in the sources

Code comments name where a change came from; these projects are among them:

- [skornuta/victory-memory-stack](https://github.com/skornuta/victory-memory-stack):
  the memory stack (slot eviction, allocator trim, budget packing).
- [Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD)
  and beloooo: renderer ports, the heaps' records at submit.
- [DexNom/VIctory](https://github.com/DexNom/VIctory),
  [fxceless/victory-fork](https://github.com/fxceless/victory-fork),
  [Steenax6/VIctory-NVID](https://github.com/Steenax6),
  [CuteBooty/victory-8gb](https://github.com/CuteBooty), PalmVIDev, Vice-Tay.
- [ItsMK1/VIctory-MnK-patches](https://github.com/ItsMK1) (GPL-3.0): mouse and
  keyboard input.
- aki-runtime and mandy: the NaN-safe saturate and the HDR range clamp.

## Not part of this repository

- NVIDIA Streamline, DLSS and Reflex are NVIDIA's; they are loaded at run time
  from a folder the user supplies.
- AMD FidelityFX files are AMD's, and Microsoft's Direct3D 12 Agility SDK is
  Microsoft's; both are fetched from their owners only when the user agrees.
- No title's files, code, shader lists or addresses are kept here. Settings that
  name one title's programs (shader hash lists, container digests) are read from
  environment variables, empty by default, and kept outside the repository.
