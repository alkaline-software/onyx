//! The packs on the `fonts` release, each with its size and SHA-256.
//! Written by `scripts/font-packs.R` with the zips: edit that, not this.

use crate::faces::Pack;

pub const PACKS: &[Pack] = &[
    Pack { key: "literata", bytes: 330434, sha256: "1ae68b905626328553a42c10a2ada231cdc6b18c372dbc13c0474250de1e99a4" },
    Pack { key: "newsreader", bytes: 246192, sha256: "50ad089cf7a56abaeef757523df75ed40c85d61c5fc999fec7a034ff2b6bd6d5" },
    Pack { key: "lora", bytes: 271614, sha256: "e77b6b1ce89a946762f199f562180b9412419c0b200c61e38162422d38d48862" },
    Pack { key: "source-sans", bytes: 414453, sha256: "18197966e383ef7fc5d168222e7513862614180255d81731f3fc565720ee2926" },
    Pack { key: "inter", bytes: 637462, sha256: "10cfe3da8fe9225ec16a69d48d8a56706dc33ce4518724a634c799dd7a9ed787" },
    Pack { key: "geist", bytes: 152674, sha256: "2173a2f29d458d0a1161e5e0b753841ef168ff6c019cad3149b93f78b44bb188" },
    Pack { key: "geist-mono", bytes: 184145, sha256: "0642b9631286db3766dc89bf9af3934c115d8918eab9976cf1c9bab0b87cd8a0" },
    Pack { key: "plex-mono", bytes: 171307, sha256: "735d6d5a405cb3b0846f5ad9dab5a7d2b8f46e7a8a6a57bfd470e7ee3f52fb1e" },
    Pack { key: "maple", bytes: 548500, sha256: "9b81c3d2dd678b46acca4cdcc82f900d274f1840854e6c9ee3942a962b004020" },
    Pack { key: "noto-sans-sc", bytes: 14652522, sha256: "46a5e0b16faa35b52ebb5e7957c977c8bf5fde660cd45426b1dd1694f8105c58" },
    Pack { key: "wenkai", bytes: 26174320, sha256: "7fe3ed76f56f5f58ae136341ca321aac1420f68f577b56602020b633d627b4e0" },
];
