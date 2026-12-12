//! Cards and the Scoundrel dungeon deck.

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Suit {
    Spades,
    Clubs,
    Diamonds,
    Hearts,
}

impl Suit {
    pub const ALL: [Suit; 4] = [Suit::Spades, Suit::Clubs, Suit::Diamonds, Suit::Hearts];

    pub const fn symbol(self) -> char {
        match self {
            Suit::Spades => '♠',
            Suit::Clubs => '♣',
            Suit::Diamonds => '♦',
            Suit::Hearts => '♥',
        }
    }
}

/// What a card does when played. In Scoundrel the suit decides this.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Monster,
    Weapon,
    Potion,
}

impl Kind {
    pub const fn name(self) -> &'static str {
        match self {
            Kind::Monster => "monster",
            Kind::Weapon => "weapon",
            Kind::Potion => "potion",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Card {
    pub suit: Suit,
    /// 2-14, where J=11, Q=12, K=13, A=14.
    pub rank: u8,
}

impl Card {
    pub const fn new(suit: Suit, rank: u8) -> Self {
        Self { suit, rank }
    }

    pub const fn kind(self) -> Kind {
        match self.suit {
            Suit::Spades | Suit::Clubs => Kind::Monster,
            Suit::Diamonds => Kind::Weapon,
            Suit::Hearts => Kind::Potion,
        }
    }

    pub const fn is_monster(self) -> bool {
        matches!(self.kind(), Kind::Monster)
    }

    /// Strength, weapon power or healing amount, depending on the kind.
    pub const fn value(self) -> i32 {
        self.rank as i32
    }

    pub const fn rank_label(self) -> &'static str {
        match self.rank {
            2 => "2",
            3 => "3",
            4 => "4",
            5 => "5",
            6 => "6",
            7 => "7",
            8 => "8",
            9 => "9",
            10 => "10",
            11 => "J",
            12 => "Q",
            13 => "K",
            14 => "A",
            _ => "?",
        }
    }
}

impl fmt::Display for Card {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.rank_label(), self.suit.symbol())
    }
}

/// The 44-card dungeon: a standard deck without jokers, red face cards and red aces.
pub fn dungeon_deck() -> Vec<Card> {
    Suit::ALL
        .into_iter()
        .flat_map(|suit| (2..=14).map(move |rank| Card::new(suit, rank)))
        .filter(|card| card.is_monster() || card.rank <= 10)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dungeon_deck_has_44_cards() {
        let deck = dungeon_deck();
        let count = |kind| deck.iter().filter(|c| c.kind() == kind).count();
        assert_eq!(deck.len(), 44);
        assert_eq!(count(Kind::Monster), 26);
        assert_eq!(count(Kind::Weapon), 9);
        assert_eq!(count(Kind::Potion), 9);
    }

    #[test]
    fn labels() {
        assert_eq!(Card::new(Suit::Spades, 14).to_string(), "A♠");
        assert_eq!(Card::new(Suit::Diamonds, 10).to_string(), "10♦");
    }
}
