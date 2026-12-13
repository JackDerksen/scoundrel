# Scoundrel

*A solo dungeon crawl through 44 cards, for your terminal. Built with [MinUI](https://crates.io/crates/minui).*

Scoundrel is a single-player card game: a deck of playing cards becomes a dungeon, and you go
through it one room at a time. Monsters hit hard, weapons wear out and potions run short. Most
runs end with you face-down on the dungeon floor, but that's half the fun!

<p align="center">
  <img src="assets/main.png" alt="The Scoundrel title screen: the name in big block letters above a hand of four cards" width="100%">
</p>

<p align="center">
  <img src="assets/mid-room.png" alt="A run in room 5: pointing at a 2 of spades previews 14 or 12 health, and a 9 of diamonds sits under the queen and 10 it has slain" width="100%">
</p>

## Quick start

After cloning the repo:

```bash
cargo run --release
```

Or install it to `~/.local/bin`, so you can start a run in any terminal:

```bash
./install.sh
```

Press `?` in the game whenever you need the rules.

## How to play

### The deck

Start with a standard 52-card deck and throw out the jokers, the red face cards and the red aces.
That leaves 44 cards:

| Cards | Kind | What they do |
|---|---|---|
| ♠ Spades and ♣ Clubs, 2 to A | **Monsters** (26) | Hit you for their rank: J = 11, Q = 12, K = 13, A = 14 |
| ♦ Diamonds, 2 to 10 | **Weapons** (9) | Take the edge off each fight |
| ♥ Hearts, 2 to 10 | **Potions** (9) | Heal you for their rank |

You start with **20 health**. You never get more than 20, however hard you drink.

### Rooms

Each room is four cards dealt face up. You have two options:

1. **Face it.** Play three of the four cards, one at a time. The fourth stays behind and becomes
   part of the next room. Once you play a card, you're committed to facing that room.
2. **Skip it** (`s`). The four cards go to the bottom of the deck, and you'll meet them again later.
   You can't skip two rooms in a row.

### Monsters ♠ ♣

- **Bare-handed**, you take the monster's full rank as damage.
- **With a weapon**, you take the monster's rank minus the weapon's (never less than 0).

When your weapon can be used, the game asks which you'd like. Taking a 2 of clubs bare-handed to
keep your weapon sharp for something bigger is usually a good idea.

### Weapons ♦

Playing a weapon equips it and throws away the old one, along with any monsters stacked on it.

Weapons **dull with use**. Once a weapon has slain a monster, it only works on monsters *weaker*
than the last one it slew. Slain monsters fan out on top of the weapon, so its current limit is
always on the table. A 9 of diamonds that just killed a 5 now only handles 2s, 3s and 4s.

### Potions ♥

A potion heals its rank, up to 20. You get **one potion per room**. A second one in the same room
heals nothing and is gone.

### Winning and losing

- **Survive the whole deck** and your score is the health you have left. If you finish at full
  health and your last card was a potion, its value is added on top.
- **Hit 0 health** and your score is your final health, which a big hit can push below zero,
  minus the strength of every monster still in the dungeon. Overkill counts against you.

## Controls

Everything works with the keyboard or the mouse.

| Key | What it does |
|---|---|
| `1` to `4` | Play that card (or click it) |
| `←` `→` then `Enter` | Pick a card with the arrow keys (`h`/`l` and `Tab` work too) |
| `w` / `b` | Fight with your weapon or bare-handed, when asked (`Esc` backs out) |
| `s` | Skip the room |
| `?` | Rules |
| `p` | Replay the same dungeon from the beginning (press twice during play to confirm) |
| `r` | New run (press twice, so you don't throw away a good run) |
| `q` | Quit (also press twice) |
| `Ctrl+C` / `Ctrl+Q` | Quit right away |

Animations finish the moment you press a key, so fast players never have to wait.

### What's on the table

- **Under each card**, a hint says what playing it does: `−11`, `+5`, `equip`, or `wasted` for a
  potion you can't use. A `!` means it would kill you.
- **Point at a card** (with the mouse or the arrow keys) to see the result on the health bar.
  Solid red is damage you take either way. Dotted red is the extra damage you'd take bare-handed.
  The right edge shows where you'd end up: `→ 13 or 6`, weapon first.
- **The weapon fan** shows your weapon, the monsters it has slain, and the limit it's down to.
- **The deck** gets a new back design every run: lattice, grid, frames, waves, dots or stripes.
  Got a favourite? Pin it with `card_back` in the config.

## Your terminal

- **Size:** at least **79 × 20**. Bigger terminals get bigger cards (at **97 × 24**,
  **109 × 26** and **126 × 28**) and roomier spacing, and the table stays centred.
- **Colour:** truecolor looks best. Other terminals get a 256- or 16-colour approximation.
- **Fonts:** no Nerd Font required. Ghostty and WezTerm ship Nerd Font symbols, so there the suits
  use its matching card icons; everywhere else they use the plain ♠ ♣ ♦ ♥.
- **Motion:** prefer things to stay still? Use `--reduced-motion` or `SCOUNDREL_REDUCED_MOTION=1`.

## Configuration and themes

Scoundrel reads an optional config from `~/.config/scoundrel/config.toml`, or from
`$XDG_CONFIG_HOME/scoundrel/config.toml` when that's set. Use `--config <path>` to point it
anywhere else. Every key is optional; anything you leave out keeps its default, the viis theme.

For a fully commented starting point:

```bash
scoundrel --print-config > ~/.config/scoundrel/config.toml
```

A config looks like this:

```toml
reduced_motion = false
suits = "auto"   # "nerd" for Nerd Font card icons, "unicode" for ♠ ♣ ♦ ♥
card_back = "random"   # or "lattice", "grid", "frames", "waves", "dots", "stripes"

[theme]
# The palette, using Cloak's role names:
# background, foreground, surface, context, dark_gray, mid_gray, light_gray,
# red, green, yellow, blue, purple, orange (plus recessed, selection and light_*).
background = "#282828"
foreground = "#EBDBB2"
blue = "#83A598"
purple = "#D3869B"

[theme.roles]
# What the game uses each colour for: a colour, or the name of a palette role.
weapon = "orange"
damage = "#FB4934"
```

- **Colours** can be `"#RRGGBB"` or `"#RGB"` strings, or `0xRRGGBB` numbers.
- **Greys you leave out** are worked out from `background` and `foreground`. Two lines are enough
  for a consistent theme, light or dark.
- **Roles** are `monster`, `weapon`, `potion`, `heal`, `damage`, `warning`, `highlight`,
  `text_muted`, `text_subtle`, `shadow`, `rule`, `card_face`, `card_back`, `card_back_pattern`,
  `card_border`, `card_focus`, `progress_start`, `progress_end` and `progress_empty`. By default
  monsters use `foreground`, weapons `blue`, potions and healing `purple`, damage `red` and warnings
  `orange`, and the header's progress squares fill from `light_gray` to `purple` over `dark_gray`.
- **Changes** take effect the next time you start the game. A broken config stops Scoundrel
  before the game opens, with a message naming the file and the key at fault.

The palette keys match those of [Cloak](https://github.com/JackDerksen/cloak), so a Cloak theme's `[palette]`
table can be pasted under `[theme]` as it is, or Cloak can write Scoundrel's theme for you.

## Strategy tips

- **Don't waste a fresh weapon on small fry.** A new 9 spent on a 3 can only handle 2s afterwards.
  Fight small monsters bare-handed and save the weapon for the big ones.
- **Fight the biggest monster first.** A weapon only works on monsters weaker than its last kill,
  so if a room has a 10 and a 6, take the 10 first and the 6 still counts.
- **Choose the card you leave behind.** The fourth card joins the next room, so leave a potion you
  can't drink yet, or a weapon you'll want later.
- **Skipping only delays the room.** Skipped cards go to the bottom of the deck, not away. Skip
  when you're weak or unarmed and there's a chance to get stronger first.
- **Don't drink at full health.** Healing stops at 20, and a second potion in the same room is
  wasted anyway.
- **Keep an eye on the aces.** The two black aces hit for 14. Know whether they're still out there.

## More card games

Scoundrel has two siblings for your terminal, built on the same engine:

- **[Solitaire](https://github.com/JackDerksen/solitaire)**, the classic Klondike: build every
  suit from ace to king, with hints, undo and drag and drop.
- **[Golf](https://github.com/JackDerksen/golf)**, a quick patience game: clear seven columns onto
  one pile, a rank up or down at a time.

## Credits

Scoundrel the card game was designed by Zach Gage and Kurt Bieg. This is an unofficial terminal
version, made with love and a ton of box-drawing characters.
