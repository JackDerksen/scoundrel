//! Scoundrel rules.
//!
//! The game is a plain state machine with no knowledge of the UI. Every change it makes is
//! also recorded as an [`Event`], which the UI drains to drive animations and the log.

use std::collections::VecDeque;

use rand::seq::SliceRandom;

use crate::card::{Card, Kind, dungeon_deck};

pub const MAX_HEALTH: i32 = 20;
pub const ROOM_SIZE: usize = 4;
/// Cards played before the room refills; the last card carries over.
pub const PLAYS_PER_ROOM: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Playing,
    Won,
    Dead,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attack {
    Weapon,
    BareHanded,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Dealt {
        slot: usize,
        card: Card,
    },
    Fought {
        slot: usize,
        monster: Card,
        attack: Attack,
        damage: i32,
    },
    Equipped {
        slot: usize,
        weapon: Card,
    },
    Healed {
        slot: usize,
        potion: Card,
        amount: i32,
    },
    PotionWasted {
        slot: usize,
        potion: Card,
    },
    Skipped {
        cards: Vec<(usize, Card)>,
    },
    NewRoom,
    Won,
    Died {
        killer: Card,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayError {
    GameOver,
    EmptySlot,
    WeaponUnusable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipError {
    GameOver,
    AlreadyPlaying,
    SkippedLastRoom,
    RoomNotFull,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub room: u32,
    pub monsters_slain: u32,
    pub damage_taken: i32,
    pub healed: i32,
    pub skips: u32,
}

/// What playing a card would do right now, for UI previews.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preview {
    Fight { weapon: Option<i32>, bare: i32 },
    Equip,
    Heal(i32),
    Wasted,
}

#[derive(Clone)]
pub struct Game {
    deck: VecDeque<Card>,
    room: [Option<Card>; ROOM_SIZE],
    health: i32,
    weapon: Option<Card>,
    /// Monsters slain with the current weapon, oldest first.
    slain: Vec<Card>,
    plays_this_room: u8,
    potion_used: bool,
    skipped_last_room: bool,
    last_played: Option<Card>,
    phase: Phase,
    killer: Option<Card>,
    stats: Stats,
    events: Vec<Event>,
}

impl Game {
    /// A new game with a freshly shuffled dungeon.
    pub fn shuffled() -> Self {
        let mut deck = dungeon_deck();
        deck.shuffle(&mut rand::rng());
        Self::with_deck(deck)
    }

    /// A new game with the given deck order (top first). The first room is dealt immediately.
    pub fn with_deck(deck: Vec<Card>) -> Self {
        let mut game = Self {
            deck: deck.into(),
            room: [None; ROOM_SIZE],
            health: MAX_HEALTH,
            weapon: None,
            slain: Vec::new(),
            plays_this_room: 0,
            potion_used: false,
            skipped_last_room: false,
            last_played: None,
            phase: Phase::Playing,
            killer: None,
            stats: Stats {
                room: 1,
                ..Stats::default()
            },
            events: Vec::new(),
        };
        game.fill_room();
        game
    }

    // ---- Queries ----

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn health(&self) -> i32 {
        self.health
    }

    pub fn weapon(&self) -> Option<Card> {
        self.weapon
    }

    pub fn room(&self) -> &[Option<Card>; ROOM_SIZE] {
        &self.room
    }

    pub fn deck_len(&self) -> usize {
        self.deck.len()
    }

    pub fn stats(&self) -> Stats {
        self.stats
    }

    pub fn killer(&self) -> Option<Card> {
        self.killer
    }

    pub fn potion_used(&self) -> bool {
        self.potion_used
    }

    /// The weapon only works on monsters weaker than this.
    pub fn weapon_limit(&self) -> Option<u8> {
        self.weapon?;
        self.slain.last().map(|m| m.rank)
    }

    pub fn can_use_weapon_on(&self, monster: Card) -> bool {
        self.weapon.is_some() && self.weapon_limit().is_none_or(|limit| monster.rank < limit)
    }

    pub fn damage(&self, monster: Card, attack: Attack) -> i32 {
        match (attack, self.weapon) {
            (Attack::Weapon, Some(w)) => (monster.value() - w.value()).max(0),
            _ => monster.value(),
        }
    }

    pub fn skip_error(&self) -> Option<SkipError> {
        if self.phase != Phase::Playing {
            Some(SkipError::GameOver)
        } else if self.plays_this_room > 0 {
            Some(SkipError::AlreadyPlaying)
        } else if self.skipped_last_room {
            Some(SkipError::SkippedLastRoom)
        } else if self.room.iter().any(Option::is_none) {
            Some(SkipError::RoomNotFull)
        } else {
            None
        }
    }

    pub fn can_skip(&self) -> bool {
        self.skip_error().is_none()
    }

    pub fn preview(&self, slot: usize) -> Option<Preview> {
        let card = (*self.room.get(slot)?)?;
        Some(match card.kind() {
            Kind::Monster => Preview::Fight {
                weapon: self
                    .can_use_weapon_on(card)
                    .then(|| self.damage(card, Attack::Weapon)),
                bare: self.damage(card, Attack::BareHanded),
            },
            Kind::Weapon => Preview::Equip,
            Kind::Potion if self.potion_used => Preview::Wasted,
            Kind::Potion => Preview::Heal(card.value().min(MAX_HEALTH - self.health)),
        })
    }

    /// Final score: remaining health when you survive (plus the potion bonus at full health),
    /// otherwise your final (zero or negative) health minus the strength of every monster left
    /// in the dungeon.
    pub fn score(&self) -> i32 {
        match self.phase {
            Phase::Dead => self.health - self.remaining_monster_strength(),
            _ => {
                let bonus = match self.last_played {
                    Some(c) if c.kind() == Kind::Potion && self.health == MAX_HEALTH => c.value(),
                    _ => 0,
                };
                self.health + bonus
            }
        }
    }

    pub fn remaining_monster_strength(&self) -> i32 {
        self.room
            .iter()
            .flatten()
            .chain(self.deck.iter())
            .filter(|c| c.is_monster())
            .map(|c| c.value())
            .sum()
    }

    /// Takes the events recorded since the last call.
    pub fn drain_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    // ---- Actions ----

    /// Plays the card in `slot`. `attack` only matters for monsters.
    pub fn play(&mut self, slot: usize, attack: Attack) -> Result<(), PlayError> {
        if self.phase != Phase::Playing {
            return Err(PlayError::GameOver);
        }
        let card = self
            .room
            .get(slot)
            .copied()
            .flatten()
            .ok_or(PlayError::EmptySlot)?;
        if card.is_monster() && attack == Attack::Weapon && !self.can_use_weapon_on(card) {
            return Err(PlayError::WeaponUnusable);
        }

        self.room[slot] = None;
        self.plays_this_room += 1;
        self.last_played = Some(card);

        match card.kind() {
            Kind::Monster => {
                let damage = self.damage(card, attack);
                if attack == Attack::Weapon {
                    self.slain.push(card);
                }
                self.health -= damage;
                self.stats.damage_taken += damage;
                self.stats.monsters_slain += 1;
                self.events.push(Event::Fought {
                    slot,
                    monster: card,
                    attack,
                    damage,
                });

                if self.health <= 0 {
                    self.phase = Phase::Dead;
                    self.killer = Some(card);
                    self.events.push(Event::Died { killer: card });
                    return Ok(());
                }
            }
            Kind::Weapon => {
                self.weapon = Some(card);
                self.slain.clear();
                self.events.push(Event::Equipped { slot, weapon: card });
            }
            Kind::Potion if self.potion_used => {
                self.events.push(Event::PotionWasted { slot, potion: card });
            }
            Kind::Potion => {
                let amount = card.value().min(MAX_HEALTH - self.health);
                self.health += amount;
                self.potion_used = true;
                self.stats.healed += amount;
                self.events.push(Event::Healed {
                    slot,
                    potion: card,
                    amount,
                });
            }
        }

        if self.deck.is_empty() && self.room.iter().all(Option::is_none) {
            self.phase = Phase::Won;
            self.events.push(Event::Won);
        } else if self.plays_this_room >= PLAYS_PER_ROOM || self.room.iter().all(Option::is_none) {
            self.skipped_last_room = false;
            self.next_room();
        }
        Ok(())
    }

    /// Flees the room: its cards go to the bottom of the deck and a new room is dealt.
    pub fn skip(&mut self) -> Result<(), SkipError> {
        if let Some(err) = self.skip_error() {
            return Err(err);
        }
        let cards: Vec<(usize, Card)> = self
            .room
            .iter_mut()
            .enumerate()
            .filter_map(|(slot, card)| card.take().map(|c| (slot, c)))
            .collect();
        self.deck.extend(cards.iter().map(|&(_, c)| c));
        self.events.push(Event::Skipped { cards });

        self.skipped_last_room = true;
        self.stats.skips += 1;
        self.next_room();
        Ok(())
    }

    fn next_room(&mut self) {
        self.plays_this_room = 0;
        self.potion_used = false;
        self.stats.room += 1;
        self.events.push(Event::NewRoom);
        self.fill_room();
    }

    /// Fills empty slots from the top of the deck, leaving carried-over cards in place.
    fn fill_room(&mut self) {
        for (slot, place) in self.room.iter_mut().enumerate() {
            if place.is_none()
                && let Some(card) = self.deck.pop_front()
            {
                *place = Some(card);
                self.events.push(Event::Dealt { slot, card });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::Suit::*;

    fn c(suit: crate::card::Suit, rank: u8) -> Card {
        Card::new(suit, rank)
    }

    fn game(cards: &[Card]) -> Game {
        let mut g = Game::with_deck(cards.to_vec());
        g.drain_events();
        g
    }

    #[test]
    fn deals_first_room() {
        let g = Game::shuffled();
        assert!(g.room().iter().all(Option::is_some));
        assert_eq!(g.deck_len(), 40);
    }

    #[test]
    fn bare_handed_fight_takes_full_damage() {
        let mut g = game(&[
            c(Spades, 9),
            c(Clubs, 2),
            c(Clubs, 3),
            c(Clubs, 4),
            c(Clubs, 5),
        ]);
        g.play(0, Attack::BareHanded).unwrap();
        assert_eq!(g.health(), 11);
        assert_eq!(g.play(1, Attack::Weapon), Err(PlayError::WeaponUnusable));
    }

    #[test]
    fn weapon_reduces_damage_and_degrades() {
        let deck = [
            c(Diamonds, 5),
            c(Spades, 9),
            c(Clubs, 10),
            c(Clubs, 8),
            c(Clubs, 2),
        ];
        let mut g = game(&deck);
        g.play(0, Attack::BareHanded).unwrap();
        g.play(1, Attack::Weapon).unwrap();
        assert_eq!(g.health(), 16);
        assert_eq!(g.weapon_limit(), Some(9));
        assert!(!g.can_use_weapon_on(c(Clubs, 10)));
        assert!(!g.can_use_weapon_on(c(Clubs, 9)));
        assert!(g.can_use_weapon_on(c(Clubs, 8)));
    }

    #[test]
    fn new_weapon_resets_degradation() {
        let deck = [
            c(Diamonds, 5),
            c(Spades, 9),
            c(Diamonds, 3),
            c(Clubs, 10),
            c(Clubs, 2),
        ];
        let mut g = game(&deck);
        g.play(0, Attack::BareHanded).unwrap();
        g.play(1, Attack::Weapon).unwrap();
        g.play(2, Attack::BareHanded).unwrap();
        assert_eq!(g.weapon(), Some(c(Diamonds, 3)));
        assert_eq!(g.weapon_limit(), None);
    }

    #[test]
    fn only_one_potion_per_room() {
        let deck = [
            c(Spades, 8),
            c(Hearts, 5),
            c(Hearts, 4),
            c(Clubs, 2),
            c(Clubs, 3),
        ];
        let mut g = game(&deck);
        g.play(0, Attack::BareHanded).unwrap();
        g.play(1, Attack::BareHanded).unwrap();
        g.play(2, Attack::BareHanded).unwrap();
        assert_eq!(g.health(), 17);
        let events = g.drain_events();
        assert!(events.contains(&Event::PotionWasted {
            slot: 2,
            potion: c(Hearts, 4)
        }));
    }

    #[test]
    fn healing_caps_at_max() {
        let mut g = game(&[
            c(Hearts, 9),
            c(Clubs, 2),
            c(Clubs, 3),
            c(Clubs, 4),
            c(Clubs, 5),
        ]);
        assert_eq!(g.preview(0), Some(Preview::Heal(0)));
        g.play(0, Attack::BareHanded).unwrap();
        assert_eq!(g.health(), MAX_HEALTH);
    }

    #[test]
    fn room_refills_after_three_plays_keeping_leftover() {
        let deck: Vec<Card> = (2..=8).map(|r| c(Clubs, r)).collect();
        let mut g = game(&deck);
        for slot in 0..3 {
            g.play(slot, Attack::BareHanded).unwrap();
        }
        assert_eq!(g.room()[3], Some(c(Clubs, 5)));
        assert_eq!(g.room()[0], Some(c(Clubs, 6)));
        assert_eq!(g.stats().room, 2);
        assert!(g.can_skip());
    }

    #[test]
    fn cannot_skip_twice_or_mid_room() {
        let deck: Vec<Card> = (2..=13).map(|r| c(Clubs, r)).collect();
        let mut g = game(&deck);
        g.skip().unwrap();
        assert_eq!(g.deck_len(), 8);
        assert_eq!(g.room()[0], Some(c(Clubs, 6)));
        assert_eq!(g.skip(), Err(SkipError::SkippedLastRoom));
        g.play(0, Attack::BareHanded).unwrap();
        assert_eq!(g.skip(), Err(SkipError::AlreadyPlaying));
    }

    #[test]
    fn dying_ends_the_game_and_scores_remaining_monsters() {
        let deck = [
            c(Spades, 14),
            c(Spades, 13),
            c(Hearts, 2),
            c(Clubs, 3),
            c(Clubs, 4),
        ];
        let mut g = game(&deck);
        g.play(0, Attack::BareHanded).unwrap();
        g.play(1, Attack::BareHanded).unwrap();
        assert_eq!(g.phase(), Phase::Dead);
        assert_eq!(g.killer(), Some(c(Spades, 13)));
        // 20 - 14 - 13 leaves -7 health, then the 3 and 4 still in the room count against it.
        assert_eq!(g.health(), -7);
        assert_eq!(g.score(), -7 - (3 + 4));
        assert_eq!(g.play(2, Attack::BareHanded), Err(PlayError::GameOver));
    }

    #[test]
    fn clearing_the_deck_wins() {
        let deck = [c(Clubs, 2), c(Hearts, 3), c(Clubs, 4), c(Diamonds, 2)];
        let mut g = game(&deck);
        g.play(0, Attack::BareHanded).unwrap();
        g.play(2, Attack::BareHanded).unwrap();
        g.play(3, Attack::BareHanded).unwrap();
        // Last card carried into a final room of one.
        assert_eq!(g.phase(), Phase::Playing);
        g.play(1, Attack::BareHanded).unwrap();
        assert_eq!(g.phase(), Phase::Won);
        assert_eq!(g.score(), 17);
    }

    #[test]
    fn full_health_potion_bonus() {
        let deck = [c(Clubs, 2), c(Hearts, 3), c(Diamonds, 4), c(Hearts, 5)];
        let mut g = game(&deck);
        g.play(0, Attack::BareHanded).unwrap();
        g.play(1, Attack::BareHanded).unwrap();
        g.play(2, Attack::BareHanded).unwrap();
        g.play(3, Attack::BareHanded).unwrap();
        assert_eq!(g.phase(), Phase::Won);
        assert_eq!(g.health(), MAX_HEALTH);
        assert_eq!(g.score(), MAX_HEALTH + 5);
    }

    #[test]
    fn random_games_always_terminate() {
        for _ in 0..200 {
            let mut g = Game::shuffled();
            for _ in 0..200 {
                if g.phase() != Phase::Playing {
                    break;
                }
                let slot = (0..ROOM_SIZE).find(|&s| g.room()[s].is_some()).unwrap();
                let attack = match g.room()[slot] {
                    Some(m) if g.can_use_weapon_on(m) => Attack::Weapon,
                    _ => Attack::BareHanded,
                };
                g.play(slot, attack).unwrap();
            }
            assert_ne!(g.phase(), Phase::Playing);
        }
    }
}
