use std::fmt;

macro_rules! index_newtype {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(u32);

        impl $name {
            /// Wraps a position, saturating at `u32::MAX` (4 billion is more history than
            /// any repository has).
            #[must_use]
            pub fn new(index: usize) -> Self {
                Self(u32::try_from(index).unwrap_or(u32::MAX))
            }

            /// The position as a `usize`, for indexing.
            #[must_use]
            pub fn index(self) -> usize {
                self.0 as usize
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}({})", stringify!($name), self.0)
            }
        }
    };
}

index_newtype! {
    /// A position on the first-parent chain: `0` is the oldest commit that was analysed.
    ///
    /// ```
    /// use git_obit::lifecycle::CommitIdx;
    ///
    /// assert!(CommitIdx::new(3) < CommitIdx::new(7));
    /// assert_eq!(CommitIdx::new(7).distance_from(CommitIdx::new(3)), 4);
    /// ```
    CommitIdx
}

index_newtype! {
    /// The identity of a function across its whole life, assigned in order of first
    /// appearance. Renames and moves keep it.
    LifeId
}

impl CommitIdx {
    /// How many commits lie between `earlier` and `self` (zero if `earlier` is not earlier).
    #[must_use]
    pub fn distance_from(self, earlier: Self) -> u32 {
        self.0.saturating_sub(earlier.0)
    }
}
