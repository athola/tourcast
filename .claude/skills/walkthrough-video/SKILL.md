---
name: walkthrough-video
description: Use when choosing shots, cutting, captioning, grading, scoring or labelling a property video, or when considering any tool that would change its pictures. Covers what keeps a walkthrough looking like the real house, shot length and order, disclosure rules, and Matterport's terms.
---

# A walkthrough that looks like the house

The video is evidence about a home someone may buy. Every frame must be the
tour as Matterport draws it. What makes a property video look generated is
picture that was never photographed, so do not add any.

## Never

- Generated or AI-animated footage, image-to-video, virtual staging, sky swaps,
  object removal.
- Interpolated frames (`minterpolate`, RIFE, "smooth" slow motion). They smear
  door frames and railings. If motion stutters, fix the recording.
- AI upscaling or sharpening. Record at the size you deliver.
- Zooms, shakes, light leaks or speed ramps added afterwards.
- Hiding Matterport's mark or the preview watermark.

## Allowed

Choosing shots, trimming, hard cuts, captions, a voiceover, the end card. Leave
colour alone: the scan is already graded, and a second grade makes paint and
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
- Keep one shot per room, about 3 seconds, and 15 to 30 seconds in all.
- Cut empty bedrooms, shelves and repeats. Kitchen, living room, main bedroom
  and main bath earn their place.
- Cut straight from shot to shot. The recorder drops Matterport's own fades.

- `--stops` keeps whole stops. If a pan ends behind a wall, trim it with ffmpeg.

## Flaws in the scan

Matterport stitches each view from several photos, and the joins leave ragged
edges on things near the camera: counter edges, fan blades, ceiling beams, wall
ends. They stay on the same spot of the object as the camera turns, so filming
again does not help. Check the first, middle and last frame of every shot at full
size. Odd staging, such as an elaborately folded napkin, looks just as false.

Never repaint them. Frame them out, trim the pan, or drop the stop. To reframe
without going soft, call `capture/dist/record.js` with a larger `width` and
`height` in the same shape, such as 1620 by 2880, and crop that. Keep the crop
still.

Watch the result at full size before sending it. A contact sheet hides judder,
blur and leftover buttons.

## Say what it is

- Do not call it filmed, or drone, or live. It is made from a 3D tour.
- If anything in the picture was altered, say so on the video and keep the
  original. California's AB 723 requires that for altered listing images; check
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

Tested here: frame stepping, fades, the reel's controls. Read in the source:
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
