# 0032: Android tells the server a position at most once a minute

Status: proposed (2026-12-29). Changes one sentence of ADR 0013 ("Saving") and of ADR 0015 ("sent right away") for the
Android app; the server and the web client are as before.

## Context
Every saved position is two requests: the server is asked first, so that another device's place is never written over
(ADR 0015, amendment 3), then the position goes. The app did that every 15 seconds while an audiobook plays and for
every page of a comic: 480 requests for an hour of listening. Between two of them a mobile radio does not get back to
sleep, and a downloaded book needs the network for nothing else.

## Decision
- **On the phone at once.** Every position is written to Room and to the outbox as before, at the same moments: every
  15 seconds of an audiobook, 2 seconds after a comic page, 5 seconds after an ebook page. The app dying, the battery
  or a tunnel cost no more than they did.
- **At the server at most once a minute per book** while somebody reads or listens on (`ProgressStore.keep`). The first
  position of a sitting goes at once.
- **At once when they stop** (`ProgressStore.settle`): pause, the end, closing the player, leaving the reader, the screen
  going off, another app in front. So a device that is picked up afterwards has the last place, as before.
- **With whatever else goes.** The outbox sends a position that waits together with anything else it sends; for an
  audiobook that is the listening time, once a minute. A reader who stays on one page is not waited for: the position
  goes by itself half a minute after the minute, if the phone is awake.
- The rule of ADR 0015 is untouched: the server is asked before every send, and the question about another device's
  place comes from the same answers, a minute later at most.

## Consequences
- An hour of a comic with a page every 10 seconds is 120 requests instead of 720; an hour of an audiobook about 180
  instead of 540, in 60 bursts instead of 240.
- Another device that is opened **while** this one still plays or shows the book sees a place up to a minute (an
  audiobook: 75 seconds) old, instead of 15 seconds.

## Rejected
- **Leaving out the question before a send**: it would halve the requests again, but it is what keeps two devices from
  overwriting each other, also when one of the clocks is wrong.
- **Only at the end**: a phone that loses its network for good, or a player that runs for hours, should not leave the
  server without any news.
