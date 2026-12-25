pub mod hash;
pub mod lan;
pub mod mdns;
pub mod protocol;
pub mod tls;

pub use hash::{from_hex_32, sha256_bytes, sha256_file, to_hex};
pub use lan::{TlsLanServer, receive_file_stream, send_file_stream, send_file_tls};
pub use mdns::{
    DiscoveredPeer, MDNS_GROUP, MDNS_PORT, SERVICE_TYPE, announce_once, build_announce_packet,
    build_query_packet, discover_peers, parse_announce_packet,
};
pub use protocol::{DEFAULT_CHUNK_SIZE, ResumeReply, TransferAck, TransferOffer};
pub use tls::{build_client_config, build_server_config, load_or_generate_identity};
