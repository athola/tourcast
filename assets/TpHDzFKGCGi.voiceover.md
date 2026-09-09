# Voiceover — KB-3251 Odessa (Matterport `TpHDzFKGCGi`)

Two scripts. **Demo** is readable today. **Walked** is the better one, and
needs someone to open the tour first.

Both run ~40s against `default_walkthrough()`, plus a 6s end card, so the
finished cut is about 46s. Timecodes are offsets into the finished cut, so
0:00 is the first frame of the camera path.

## How these are written

Short declarative lines. Numbers first. No adjective a viewer cannot check
against what is on screen. The silences are deliberate — narration over every
second of a moving camera is what makes a walkthrough feel like an advert
instead of a tour. Roughly half of each script is silence, and lines land on
the holds in the camera path, not on the moves.

---

## Demo script

Every line here is checkable. The specifications come from
`assets/listing.example.json`; the dealer lines come from Longview Home
Center's own site. Nothing asserts anything about a room, because nobody on
this side has opened the tour.

| In | Out | Line |
|---|---|---|
| 0:00.5 | 0:05.5 | The Odessa, by Kabco. Four bedrooms, three baths, twenty-three forty square feet. |
| 0:07.8 | 0:09.5 | Thirty-two by eighty-two. |
| 0:11.0 | 0:13.0 | Floor plan and finishes are yours to pick. |
| 0:15.2 | 0:18.0 | Financing runs FHA, VA, or conventional. |
| 0:21.5 | 0:23.5 | In-house, if that fits better. |
| 0:26.2 | 0:28.0 | We take trade-ins. |
| 0:36.1 | 0:39.0 | Come walk it in person. |
| 0:40.4 | 0:45.6 | Longview Home Center, South Eastman Road. Jareth Guerra: nine oh three, two one two, fourteen forty. |

**Confirm the four dealer lines before you record.** Financing, in-house
programs, trade-ins and customisation were read off longviewhomecenter.com
through a search index rather than from the page directly, so they are
second-hand. You will know in a second whether they are still accurate; I
cannot.

The hold at 0:30.0–0:32.5 is deliberately silent. It is the last long pause
before the closing line, and a beat of nothing there makes the call to action
land harder than another fact would.

## Walked script

Replaces four dealer lines with what is actually on screen. **Do not record
any of these until you have watched the capture** — they are written from the
spec sheet and the plan size, not from the footage. A walkthrough that
narrates the wrong room is worse than one that says nothing.

| In | Out | Line |
|---|---|---|
| 0:11.0 | 0:12.7 | ⚠ Straight into the living room. |
| 0:15.2 | 0:17.9 | ⚠ Kitchen at the centre, island facing out. |
| 0:21.5 | 0:24.6 | ⚠ Dining fits a full table, not a nook. |
| 0:26.2 | 0:27.8 | ⚠ Utility off the kitchen. |
| 0:30.2 | 0:32.3 | ⚠ Three bedrooms on this end. |
| 0:36.1 | 0:39.7 | ⚠ Master suite sits on its own end. |

Lines 1, 2 and the closing line are unchanged from the demo script.

## Captions

`TpHDzFKGCGi.captions.srt` matches the **demo** script and covers the
walkthrough only. The closing line is spoken over the end card but is
deliberately not captioned: the card already carries the company, road and
phone number in far larger type, and a burned-in caption lands on top of the
agent block. Checked by rendering the seam, not by reading the timings.

If you record the walked script instead, the SRT needs regenerating to match.

One caption holds slightly longer than its spoken line: "Floor plan and
finishes are yours to pick" stays up until 0:13.6 against a line that ends at
0:13.0. At the spoken length it would have run at 21 characters per second,
past what is comfortable to read. Letting a caption trail the audio by a beat
is normal practice and better than paraphrasing the speech, which is what a
caption is supposed to reproduce.

## Delivery notes

- Read the phone number in digit pairs, not as a single number. It is the one
  line a viewer may need to write down, so it gets the slowest pace.
- "Twenty-three forty" rather than "two thousand three hundred and forty".
  The short form is how the number is said on a lot.
- Do not lift the pitch at the end of the spec lines. They are facts, not
  offers.
- "FHA, VA, or conventional" is a list a buyer is listening for. Put a real
  pause between each one rather than running them together.
- Leave the last line dry. No music swell under the phone number; it is the
  one thing that has to be intelligible on a phone speaker.

## Length

The demo script is 63 words across about 40 seconds. That is well under a
conversational 150 wpm, and deliberately so: the camera is moving for roughly
half the runtime.
