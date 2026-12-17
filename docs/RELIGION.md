# Religion

A Civ IV-inspired extension the owner requested, on top of the Freeciv
baseline. It does not change government, treaty legality, city ownership or
victory rules. The code is in `crates/civcraft-sim/src/sim/politics/religion.rs` and `crates/civcraft-sim/src/sim/politics/religion/`;
the numbers below come from
`data/rulesets/civcraft/content/religion.toml`, which also holds the AI's
weights. Changing it requires a rebuild.

## Founding

A civilization may found one religion, and each can be founded once in the
world. It needs the technology and one of your cities, which becomes the holy
city and gains 300 influence. Founding does not declare the faith.

| Religion | Technology | Where it is dominant |
| --- | --- | --- |
| Buddhism | Mysticism | +1 content citizen |
| Hinduism | Polytheism | +1 culture per turn |
| Judaism | Monotheism | +1 gold per turn |
| Confucianism | Code of Laws | +1 science per turn |
| Taoism | Philosophy | +1 influence per turn in that city |
| Christianity | Theology | +1 pressure on each city it spreads to |
| Islam | Education | +2 pressure along trade routes |

These bonuses apply whatever the owner has declared.

## Declared faith and policy

Declare any faith present in one of your cities, or none, and choose a policy.
Changing either starts a 10-turn wait. Manage both from the government screen.

| Policy | Effect | Attitude to a different declared faith |
| --- | --- | --- |
| Tolerant (default) | +1 culture in cities with a dominant faith | 0 |
| Devout | In cities dominated by your faith: +1 content citizen and +2 influence per turn | -4 |
| Missionary | +2 pressure from your cities dominated by your faith | -2 |

A shared declared faith gives +4 attitude. If either side has none, religion
does not affect attitude. It never declares war by itself.

## Influence and spread

Each city stores up to 1000 influence per religion. A share is that influence
out of the city's total plus 100 for the unaligned.

- A faith is **present** at 20%.
- It becomes **dominant** at 50% with a lead of 10 points, and stays dominant
  down to 40% unless another faith takes over. Otherwise the city is mixed.

Once a turn, all cities are resolved together:

- Each faith loses a hundredth of its influence, rounded up.
- The holy city gains 4, and a city's dominant faith gains 2.
- A city spreads only its dominant faith: 2 to your own cities within distance
  4. A foreign city joined to yours by roads, rails or Harbors, with no war
  between you, receives 3.
- A city gains at most 6 per faith per turn from other cities.

Captured cities keep their beliefs. A razed holy city takes its bonus pressure
with it.

## Messages

You hear when your city changes dominant faith or a faith first becomes present
there, when your city's influence does that in a foreign city you can see, and
when you or a contacted civilization changes declared faith or policy.

## AI

The AI founds and declares by the same rules, from its own cities and public
information. `religion.ai_decision` trace events explain its choices, and
`SCENARIOS.md` lists the `religion-*` scenarios that check them.
