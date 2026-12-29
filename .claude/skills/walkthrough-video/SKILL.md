---
name: walkthrough-video
description: Use when choosing shots, cutting, captioning, grading, scoring or labelling a property video, or when considering any tool that would change its pictures. Covers what keeps a walkthrough looking like the real house, shot length and order, disclosure rules, and Matterport's terms.
---

# A walkthrough that looks like the house

The video is evidence about a home someone may buy. Every frame must be the
tour as Matterport draws it, apart from edges its stitching left ragged. What
makes a property video look generated is picture that was never photographed, so
do not add any.

## Never

- Generated or AI-animated footage, image-to-video, virtual staging, sky swaps,
  object removal.
- Interpolated frames (`minterpolate`, RIFE, "smooth" slow motion). They smear
  door frames and railings. If motion stutters, fix the recording.
- AI upscaling or sharpening. Record at the size you deliver.
- Zooms, shakes, light leaks or speed ramps added afterwards.
- Hiding Matterport's mark or the preview watermark.

## Allowed

Choosing shots, trimming, hard cuts, captions, a voiceover, the end card, and
straightening an edge that is straight in the house (below). Leave colour alone: the scan is already graded, and a second grade makes paint and
flooring look like something they are not.

## Smooth motion

A screen recording drops frames and the camera judders. `capture/src/clock.ts`
stops the page's clock and moves it exactly 1/30s per frame, so each frame is
drawn in full however long that takes. `timecut` and `timesnap` work this way.
At each stop the recorder waits for the photos to sharpen before filming.

To check a recording, measure the change between neighbouring frames:

```bash
ffmpeg -v error -i footage.mp4 -vf \
  "scale=270:-1,tblend=all_mode=difference,signalstats,metadata=print:key=lavfi.signalstats.YAVG:file=-" \
  -f null - | grep YAVG
```

Within a shot the number should drift. Alternating high and low is judder. A
run near zero is a frozen picture.

## Shots

Default to the owner's highlight reel. Someone who knows the house picked those
views and pans. Then drop stops with `--stops`:

- Open on the strongest bright room, not the address or a title.
- Tell a visual story: the camera should seem to walk through the house. Arrive,
  see the living areas, then the other rooms, then the main suite. Each cut goes
  to a room next door or one just glimpsed. Never jump back across the house,
  such as from the main bath to the living room, for the sake of an ending.
- End on a compelling scene that the walk reaches by itself. The main suite
  usually gives one: bedroom, closet, then bath, finishing on the tub. Never end
  on a closet, hallway or laundry.
- Give the last shot a second longer, and choose a pan that arrives at its
  subject. Check its last frame: some pans finish on a blank wall.
- Keep one shot per room, about 3 seconds, and 15 to 30 seconds in all.
- Cut empty bedrooms, shelves and repeats. Kitchen, living room, main bedroom
  and main bath earn their place.
- When asked for the whole home, show every room instead, and expect about a
  minute. The reel leaves rooms out: list the tour's room labels, film the
  missing ones with `--views` (see `matterport-capture`), and check the video
  against the list. Say which rooms the scan could not show.
- Cut straight from shot to shot. The recorder drops Matterport's own fades.

- `--stops` keeps whole stops. If a pan ends behind a wall, trim it with ffmpeg.

## Flaws in the scan

Matterport stitches each view from several photos, and the joins leave ragged
edges on things near the camera: counter edges, fan blades, ceiling beams, wall
ends. They stay on the same spot of the object as the camera turns, so filming
again does not help. Check the first, middle and last frame of every shot at full
size.

Straighten them with `tourcast straighten`. Do not crop or zoom past them: that
loses the room and the edge is still wrong. The command moves the edge back to
its line and fills the few pixels in between with a mirror image of the surface
beside them. It generates nothing.

```bash
tourcast straighten --footage out/footage.mp4 --edges edges.json \
  --out out/straightened.mp4
```

```json
{"shots": [{"first": 0, "last": 85, "edges": [
  {"name": "counter", "key": 40, "from": [206, 2310], "to": [1130, 1984], "reach": 22},
  {"name": "blade tip", "key": 85, "from": [950, 315], "via": [[979, 292], [1017, 294]],
   "to": [1100, 329], "reach": 5, "clear": [24, 0], "hard_ends": true}
]}]}
```

- You list the edges by hand; nothing finds them for you. Frames count from 0,
  and pixels are those of the footage.
- `first` and `last` bound one stop. The camera may turn between them but not
  move; the command refuses if the frames do not line up.
- `key` is a frame showing the whole edge. Every other frame follows from it.
- `reach` is how far the ragged edge strays from the line, at least 2. Start with
  the worst bite and add a few pixels. An edge must be at least 24 pixels long.
- A straight edge is fitted to the picture. Points in `via` make it a curve,
  drawn exactly where you put it.
- `clear` removes stray picture above (or left of) and below (or right of) the
  line. Use it against plain ceiling or wall. Across anything with a pattern or
  a post, the mirror image shows.
- `hard_ends` repairs right up to both ends, for an edge that meets a corner.
- `slides`, beside `edges`, puts back a piece the scan left out of line, such as
  one length of a window bar. Straightening cannot: across a gap that wide the
  mirror image shows. The piece moves whole and the picture on each side
  stretches or closes up, so boards that cross it stay joined. Slides are made
  before edges, which then tidy the joins:
  `{"name": "bar, left", "key": 60, "from": [504, 2146], "to": [531, 2147], "depth": 26, "by": [45, 44], "room": 75}`.
  `from` and `to` are its upper (or left) side, `depth` its thickness, `by` how
  far each end moves down (or right), and `room`, which must be more than `by`,
  how much picture on each side gives way.
- Keep repairs clear of Matterport's logo. It stays still while the room turns,
  so a repair beside it smears it. Film the view again at another tilt instead.
- `fov_degrees`, beside `shots`, is the vertical field of view. It defaults to
  75, which is what Showcase uses.

Record larger than you deliver, such as 1620 by 2880, by calling
`capture/dist/record.js` with that `width` and `height`. Edges are easier to
place, and scaling down hides the repair. Then compare before and after at full
size on several frames, corners above all.

Straighten only what is straight in the house. A dent, a crack or a gap is the
house: leave it. So is odd staging, such as an elaborately folded napkin. If it
looks false, drop the stop. Use the straightened file as the footage for
`tourcast assemble`, and keep the original.

Watch the result at full size before sending it. A contact sheet hides judder,
blur and leftover buttons.

## Say what it is

- Do not call it filmed, or drone, or live. It is made from a 3D tour.
- If anything in the picture was altered, say so on the video and keep the
  original. Count a straightened edge as altered. California's AB 723 requires that for altered listing images; check
  the local rules and the MLS.

## Matterport's terms

The [Terms of Use](https://matterport.com/terms-of-use) (updated 5 August 2026)
prohibit using any "automated script, or other automated means to access, copy"
the service, and this recorder is one. We found no exception for a tour's
owner. A yes from the owner settles the owner's rights, not Matterport's. Before
publishing or running this at volume, get Matterport's permission, or use the
video export in the owner's Matterport account. Record a tour once and recut the
file; do not reopen the tour to try another edit.

## Where this comes from

Tested here: frame stepping, fades, the reel's controls, views, straightening
(on one tour). Read in the source:
[timecut](https://github.com/tungs/timecut),
[Matterport's terms](https://matterport.com/terms-of-use),
[AB 723](https://legiscan.com/CA/text/AB723/),
[Florida Realtors on AI listing video](https://www.floridarealtors.org/news-media/news-articles/2026/08/your-ai-listing-video-needs-guardrails).
Opinion, mostly from vendors, and they disagree on length:
[Inman](https://www.inman.com/2026/06/09/short-form-videos-that-engage-clients-in-30-seconds-or-less/),
[AutoReel](https://www.autoreelapp.com/faq/real-estate-reels-ideas/how-long-should-a-real-estate-reel-be-for-instagram-and-tiktok),
[PhotoUp](https://photoup.net/learn/how-to-create-a-home-walkthrough-video).
Hard cuts and leaving colour alone are our judgement. Whether AB 723 covers
video is not settled in what we read.
