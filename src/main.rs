use anyhow::{anyhow, Result};
use futures::StreamExt;
use libp2p::{
    identify,
    identity,
    ping,
    swarm::{NetworkBehaviour, SwarmEvent},
    Multiaddr, PeerId,
};
use std::{env, time::Duration};

#[derive(NetworkBehaviour)]
struct Behaviour {
    identify: identify::Behaviour,
    ping: ping::Behaviour,
}

#[tokio::main]
async fn main() -> Result<()> {
    let target: Multiaddr = env::args()
        .nth(1)
        .ok_or_else(|| anyhow!("usage: quic_identify_probe <multiaddr>"))?
        .parse()?;

    let local_key = identity::Keypair::generate_ed25519();
    let local_peer_id = PeerId::from(local_key.public());
    eprintln!("Local peer id: {local_peer_id}");
    eprintln!("Dialing: {target}");

    let mut swarm = libp2p::SwarmBuilder::with_existing_identity(local_key.clone())
        .with_tokio()
        .with_quic()
        .with_behaviour(|key| {
            let identify_cfg =
                identify::Config::new("quic-identify-probe/0.1.0".to_string(), key.public())
                    .with_push_listen_addr_updates(true);

            Ok(Behaviour {
                identify: identify::Behaviour::new(identify_cfg),
                ping: ping::Behaviour::new(
                    ping::Config::new().with_interval(Duration::from_secs(5)),
                ),
            })
        })?
        .with_swarm_config(|cfg| {
            cfg.with_idle_connection_timeout(Duration::from_secs(30))
        })
        .build();

    swarm.dial(target.clone())?;

    let timeout = tokio::time::sleep(Duration::from_secs(20));
    tokio::pin!(timeout);

    loop {
        tokio::select! {
            _ = &mut timeout => {
                return Err(anyhow!("timeout waiting for Identify from remote (dial may have failed, or remote didn't run identify)"));
            }
            ev = swarm.select_next_some() => {
                match ev {
                    SwarmEvent::ConnectionEstablished { peer_id, endpoint, .. } => {
                        eprintln!("Connection established with {peer_id} via {endpoint:?}");
                    }
                    SwarmEvent::OutgoingConnectionError { peer_id, error, .. } => {
                        return Err(anyhow!("outgoing connection error to {peer_id:?}: {error}"));
                    }
                    SwarmEvent::Behaviour(beh) => match beh {
                        BehaviourEvent::Identify(identify::Event::Received { peer_id, info, .. }) => {
                            println!("=== Identify::Received ===");
                            println!("peer_id: {peer_id}");
                            println!("protocol_version: {}", info.protocol_version);
                            println!("agent_version: {}", info.agent_version);
                            println!("observed_addr: {}", info.observed_addr);

                            println!("listen_addrs:");
                            for a in info.listen_addrs {
                                println!("  {a}");
                            }

                            println!("protocols:");
                            for p in info.protocols {
                                println!("  {p}");
                            }

                            println!("public_key: present ({})", info.public_key.key_type());

                            return Ok(());
                        }
                        BehaviourEvent::Identify(other) => {
                            eprintln!("Identify event: {other:?}");
                        }
                        BehaviourEvent::Ping(p) => {
                            eprintln!("Ping event: {p:?}");
                        }
                    },
                    other => {
                        let _ = other;
                    }
                }
            }
        }
    }
}