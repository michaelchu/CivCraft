# Sonata: final report (2026-12-14)

This report closes the build of Sonata, the computer player designed in
[the Sonata spec](superpowers/specs/2026-12-12-sonata-ai-design.md). Every wave in
the spec's order of work is done. The owner's review
([SONATA_REVIEW_AND_TUNING.md](SONATA_REVIEW_AND_TUNING.md)) was followed by two
extra waves (13 and 14), described below. The classic AI stays the default until
the owner judges Sonata's play satisfactory (owner decision, 2026-12-12).

Run Sonata with `--seat-agent SEAT=sonata` (headless only; the desktop client
refuses agent seats). Check it with `scripts/check-sonata.sh --jobs 4 --out DIR`.

For the subsequent implementation, see the [profile guide](SONATA_PROFILES.md)
and [tuning results](SONATA_TUNING_RESULTS.md). The follow-up includes the
mixed-seat replay fix, paired tests and a correction to the emergency
defender recommendation below.

## Where it stands (commit 9d4b577)

The harness ran all 36 `sonata-*` scenarios at seeds 42, 7 and 99, and 24 games
of 200 turns with Sonata in seat 1 and the classic AI in the other seats:

- **Harness seeds** (42 7 99 1 3 5 11 13 17 23 31 64): every check passes in all 12 games.
- **Fresh seeds** (2 4 6 8 9 10 12 14 15 16 18 19, reference only): four checks fail.
  - Seed 9 and seed 16: `keeps_founding_cities`.
  - Seed 10: `cities_grow_vs_classic` (2.67 against 3.83) and `campaigns_end_orderly`
    (a campaign destroyed piecemeal at turn 131).

| | Campaigns launched | Captured | Rival cities taken | Cities lost | Final cities | Score |
|---|---|---|---|---|---|---|
| Harness seeds | 24 | 6 | 6 | 9 | 165 | 4,392 |
| Fresh seeds | 27 | 7 | 7 | 14 | 161 | 3,935 |

Across the 24 games, Sonata's cities at age 60 average a larger size than the
classic seats' cities. Every city it lost was seen coming and defended.

## What it does well

- **Steady economy.** It has no government flip-flops and no runaway debt. Forced
  upkeep losses and disorder runs stay inside the checks, and research never stalls.
- **Growth.** Young cities keep a food floor and spend citizens on Workers and
  Settlers sparingly (wave 13).
- **Defence.** It assesses threats from units that can reach a city within two
  turns. It garrisons border and coastal cities more heavily, heals wounded units,
  and holds a home reserve while campaigns form.
- **Diplomacy.** It holds attitudes and grudges and reads rivals by their traits,
  then corrects that from what they do. It declares war and makes peace on its own,
  and trades technology, maps and gold.
- **Government.** It leaves Despotism when the change repays its anarchy over the
  rest of the game, and puts taxmen to work to pay unit upkeep during anarchy
  (wave 14).
- **Built for the next AI.** It reads the game only through `agent_api` and keeps
  all its state in versioned memory. Its constants sit in one file, and there is a
  guide, [WRITING_AN_AGENT.md](WRITING_AN_AGENT.md).

## Where it is still weak

1. **Timid offence.** About 25 campaigns launch per 12 games and roughly a quarter
   capture their target. Waves 13 and 14 made it safer, and safety cost conquest
   (wave 12 captured 8 cities on the harness seeds).
2. **Armies that are too large.** It keeps 2–3 times the classic AI's units per
   city. That upkeep makes the anarchy bill unpayable in about 8 of 24 games, so
   those games never leave Despotism.
3. **Siege units rarely fire** in full games, though the siege scenarios pass.
4. **Sea invasions and aircraft** pass their staged scenarios but almost never
   happen in 200-turn games.
5. **Some seeds stay small.** Seed 10 fails growth in every wave, and seeds 9 and 16
   stall founding.
6. **Imagining earns little.** Siege imagining is kept: it scores about the same as
   no imagining, but one scenario needs it. The city-site tie-break is built but
   switched off, because it lowered scores.

## Recommended next steps

1. **The owner's experiment workflow** (review, "Proposed experiment workflow").
   Add versioned settings profiles for each seat, recorded in each report. Run
   paired comparisons with one setting changed at a time, validate on fresh seeds
   with rotated seats, then build personalities (expansionist, scientific,
   diplomatic, defensive) as small profile adjustments. This is the main tool for
   tuning everything below.
2. **Size armies to need.** Keep upkeep in line with the threat and the campaign
   plan, so anarchy is affordable and gold goes into growth.
3. **Bolder, better-prepared campaigns.** Find out why siege units sit idle in full
   games, and retune abort and launch margins against capture rates.
4. **Pop-rushing defenders under Despotism** for threatened young cities (wave 14
   step 3, not tried).
5. **Retune or retire imagining** once profiles make paired comparisons cheap.

## Waves

| Wave | What it built |
|---|---|
| 1 | Harness, Sonata skeleton, view queries |
| 2 | Economy, research, exploration, sites; threat assessment and garrisons |
| 3 | Land campaigns; diplomacy, attitude, trait reading, government |
| 4 | Peacetime strike forces; deals and the seed 5 provocation fix |
| 5 | Siege units in the view; stronger defence |
| 6 | Campaigns that launch; defence gaps |
| 7 | Attack quality; home reserve and young-city growth |
| 8 | Leaving Despotism and suing for peace (8A); aircraft (8B); science funding, Workers and Settlers kept out of danger (8C) |
| 9 | Imagining: site tie-break and the on/off test |
| 10 | Amphibious campaigns |
| 11 | Final pass: real founding, campaign and loss checks; the guide |
| 12 | The owner's review findings 1–6 |
| 13 | Food floor and fewer citizens spent by young cities |
| 14 | Leaving Despotism: gain over remaining turns, anarchy funding |

Each wave's design choices are in the spec's "Owner decisions", marked as the
lead's choices under the owner's autonomy.
