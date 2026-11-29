# Findings on an RTX 3070 8 GB (2026-11-29)

What was measured on one machine while the experimental runtime (branch
[`exp/vnv-runtime`](https://github.com/ihaterockstargames/sixth-star/tree/exp/vnv-runtime))
went from not starting the test title to 19.6 FPS in its gameplay, and what is
left before 30. All figures are measured on this machine by the maintainer
with `ab.bat` (gameplay = frame lines with 200 or more draws, from 120 s into
a 5-minute run, median), or on the project's stand-in title and tests where
said. Nothing here was measured by anyone else.

**Machine:** GeForce RTX 3070 8 GB (driver 610.88, Resizable BAR on),
Ryzen 7 5800X (8 cores, 16 threads), 32 GB RAM, Windows 11 Pro 26100,
1920x1080 output, Series S profile, no DLSS/FSR upscaler, no frame generation.

## Results on the test title

| Time (2026-11-29) | Runtime, build | Gameplay | Worst frame line | Preparing (copies) | Copying back | Session |
|---|---|---|---|---|---|---|
| 13:18 | `main` | 1.8 FPS (541.5 ms) | 6,268 ms | 149.2 ms (46.2) | 66.0 ms | 4 min, no crash; washed-out, banded picture |
| 13:17 | experimental, first start | — | — | — | — | crashed after 93 s while loading (commit nearly exhausted) |
| 16:09 | experimental `1c072d4` | **16.9 FPS** (59.0 ms) | 5,053 ms | 41.1 ms (21.4) | 15.6 ms | 5 min, no crash; lit, textured |
| 17:44 | experimental `06a0dc6` | **19.6 FPS** (50.9 ms) | 157.5 ms | 36.5 ms (17.7) | 15.3 ms | 5 min, no crash |

The run at 17:44 found most pipelines made by the run before it, so part of
the fall of the worst frame (5 s to 0.16 s) is a warm cache, not code. Its
scene drew fewer draws (3,787 against 4,592 a frame).

## What was found, and what changed

1. **The title would not start from an executable outside its package.**
   The runtime looked for the title's DLLs, manifest and data beside the
   executable only. `run --package` (from `main`'s launch layout) fixed it.
2. **A crash at 4 GB of commit left.** With 32 GB of RAM, a dozen pipeline
   compiles at once while the first scene loaded took Windows' commit to its
   limit, and an allocation failed (access violation). Pipeline workers are
   now held back when commit runs short (two below 6 GiB, one below 3 GiB).
3. **Memory made every frame.** The runtime made new buffers every frame
   instead of reusing them: on the stand-in, 32 card buffers and 16 upload
   buffers (165 MB) a frame. Each new page is faulted in by the thread that
   prepares the GPU's work. Pooled now: 6 a frame.
4. **Logging held the threads that logged.** One line for every shader and
   pipeline made, hundreds a second while a new part of a title loads,
   written by the thread that logged it to a window and a pipe. Logging is on
   a thread of its own now; a place in the code logs its first 20 lines,
   then one every 5 s.
5. **Releasing GPU objects on the critical path.** Dropping buffers,
   textures and heaps calls into the video memory manager. A thread of its
   own does it now (after Pokeralho/Skunk, GPL-3.0).
6. **Copies on one thread.** The title's own buffer copies are moved
   together on several threads where they do not overlap.
7. **Windows' write watch costs more than the copy.** Writing memory just
   after `GetWriteWatch` reset its tracking costs about 0.7 µs per 4 KiB
   page: 64 MB in 14.4 ms against 3.4 ms without the reset (standalone probe).
   The runtime resets the tracking every submission, so every page the CPU
   writes pays it. This is the largest cost left in the copies (item 1 below).
8. **A cache key wider than it should be.** The translator's cache key
   hashes the whole `Cargo.lock`: a dependency added anywhere made every
   translation and the 83,580 pipelines built ahead (about 45 minutes on this
   CPU) count as new.

## Where the 50.9 ms go, and what 30 FPS needs

A frame at 30 FPS is 33.3 ms. In the 17:44 run the GPU waited only 0.7 ms a
frame: the card is not the limit, the CPU is.

| Thread | ms a frame | Of it |
|---|---|---|
| Submitting thread: preparing | 36.5 | copies of title memory 17.7 (59.2 MB), textures 1.2, the rest (write watch, refreshes of host copies, sending) about 17.6 |
| Landing thread: copying GPU writes back | 15.3 | 21.6 MB, compared on the card and merged |
| GPU, waited for | 0.7 | |

The submitting thread has to come below about 30 ms, with what the title's
own threads do beside it. In order of expected gain:

1. **The title's copies on the GPU (17.7 ms).** Where both sides of a copy
   have a copy on the card, the card can copy it in well under a millisecond;
   the CPU copy and the write-watch cost of its pages go. The runtime has
   this path (`card_steps`); it is used for some copies only.
2. **Fewer write-watch resets (part of 17.7 + 17.6 ms).** Asking with reset
   only for ranges a refresh will copy, and coarser tracking for memory the
   title rewrites whole.
3. **Copy-back only what the CPU reads (15.3 ms).** Pages the GPU wrote are
   left on the card until the CPU touches them (fault-driven, as Xenia and
   shadPS4 do), instead of being merged every frame.
4. **Descriptor tables kept across frames.** Every table is built again every
   frame now; a source review estimates 10-30 ms of thread time.
5. **First start:** the pipelines built ahead should come from what the
   title offers and run without an hour of waiting.

None of these is measured yet; each will be, on this machine, before it is
claimed.

## The diagnostics build in the same scene (18:08)

A diagnostics build times every phase (at 14.3 FPS: measuring costs time
itself; the proportions are what count). Per frame:

| | ms | |
|---|---|---|
| Asking Windows which pages the title wrote (`GetWriteWatch`) | **21.5** | 318 askings over **7.5 GB** of address space, 7.43 GB of it unchanged |
| Refreshing host copies of title memory | 18.6-19.6 | about 5,700 refreshes, 4,800 of them known to copy nothing |
| The title's own copies and fills | 4.8 | 3.4 MB of copies in 5,311 pieces |
| Copies in the card's memory, planning steps on the card | 5.1-5.8, 3.4-4.0 | |
| Descriptor heap records, sending the lists | 2.9-3.2, 2.6-3.2 | |
| Waiting for the submission lock | up to 4.6 | |
| Copying GPU writes back (its own thread) | 12.3 | 21.5 MB |

The title sends 15.7 submissions a frame, and every submission asks again
about the same big buffers, hundreds of MB each, although almost nothing in
them changed. `GetWriteWatch` costs in proportion to the address range it
walks, not to what changed. That revises the plan above: the first task is to
track large, mostly unchanged buffers by page protection (a few microseconds
per 64 KiB block written, nothing for the rest; the runtime has such guards
for views already) instead of asking about them every submission. Then the
refreshes that copy nothing should be dropped before they are queued, rather
than found out one by one.
