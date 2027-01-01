use std::path::PathBuf;

#[derive(Debug, Clone, Copy)]
pub enum LinkKind {
    Symlink,
    #[cfg(windows)]
    Junction,
}

impl LinkKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Symlink => "symlink",
            #[cfg(windows)]
            Self::Junction => "junction",
        }
    }
}

#[derive(Debug)]
pub enum LinkState {
    NotLinked,
    Linked {
        kind: LinkKind,
    },
    Broken {
        kind: LinkKind,
        current_target: Option<PathBuf>,
    },
    Conflict {
        reason: String,
    },
}
