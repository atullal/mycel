//! Transport TLS configuration (post-quantum hybrid `X25519MLKEM768` preferred).

#[cfg(feature = "pq-tls")]
use std::sync::{Arc, OnceLock};

#[cfg(feature = "pq-tls")]
static PROVIDER: OnceLock<Arc<rustls::crypto::CryptoProvider>> = OnceLock::new();

/// Default `CryptoProvider` for Mycel endpoints and wake HTTPS clients:
/// `aws-lc-rs` with `X25519MLKEM768` offered first and classical ECDHE groups
/// kept as fallback for peers and relays that have not upgraded yet.
#[cfg(feature = "pq-tls")]
pub fn transport_crypto() -> Arc<rustls::crypto::CryptoProvider> {
    PROVIDER
        .get_or_init(|| {
            use rustls::crypto::aws_lc_rs::{self, kx_group};
            let mut provider = aws_lc_rs::default_provider();
            provider.kx_groups =
                vec![kx_group::X25519MLKEM768, kx_group::X25519, kx_group::SECP256R1, kx_group::SECP384R1];
            Arc::new(provider)
        })
        .clone()
}

/// Install the process-wide default rustls provider once so dependencies that
/// build `ClientConfig` without an explicit provider keep working when both
/// `ring` and `aws-lc-rs` are present in the dependency graph.
pub fn install_default_crypto_provider() {
    #[cfg(feature = "pq-tls")]
    {
        let _ = rustls::crypto::CryptoProvider::install_default((*transport_crypto()).clone());
    }
}

/// Construct an Iroh endpoint builder configured with Mycel's TLS provider.
pub fn endpoint_builder() -> iroh::endpoint::Builder {
    install_default_crypto_provider();
    let builder = iroh::Endpoint::builder(iroh::endpoint::presets::Minimal);
    #[cfg(feature = "pq-tls")]
    let builder = builder.crypto_provider(transport_crypto());
    builder
}

#[cfg(all(test, feature = "pq-tls"))]
mod tests {
    use super::*;
    use anyhow::Result;
    use iroh::endpoint::Endpoint;
    use iroh::{EndpointAddr, RelayMode, SecretKey};
    use mycel_crypto::DeviceKeys;
    use rustls::crypto::aws_lc_rs::{self, kx_group};

    const TEST_ALPN: &[u8] = b"mycel/test/pq-tls/0";

    async fn bind_loopback(override_provider: Option<Arc<rustls::crypto::CryptoProvider>>) -> Result<Endpoint> {
        let keys = DeviceKeys::generate();
        let mut builder = endpoint_builder()
            .secret_key(SecretKey::from_bytes(&keys.seed()))
            .relay_mode(RelayMode::Disabled)
            .bind_addr("127.0.0.1:0")?
            .alpns(vec![TEST_ALPN.to_vec()]);
        if let Some(provider) = override_provider {
            builder = builder.crypto_provider(provider);
        }
        Ok(builder.bind().await?)
    }

    async fn exchange(server: &Endpoint, client: &Endpoint) -> Result<()> {
        let server_ep = server.clone();
        let server_task = tokio::spawn(async move {
            let incoming = server_ep.accept().await.expect("incoming connection");
            let conn = incoming.await?;
            let (mut tx, mut rx) = conn.accept_bi().await?;
            let ping = rx.read_to_end(64).await?;
            anyhow::ensure!(ping == b"ping", "unexpected ping: {ping:?}");
            tx.write_all(b"pong").await?;
            tx.finish()?;
            conn.closed().await;
            anyhow::Ok(())
        });

        let addr = EndpointAddr::from_parts(server.id(), server.addr().addrs.iter().cloned());
        let conn = client.connect(addr, TEST_ALPN).await?;
        let (mut tx, mut rx) = conn.open_bi().await?;
        tx.write_all(b"ping").await?;
        tx.finish()?;
        let pong = rx.read_to_end(64).await?;
        assert_eq!(pong, b"pong");
        conn.close(0u32.into(), b"done");
        server_task.await??;
        Ok(())
    }

    #[test]
    fn transport_crypto_prefers_x25519mlkem768_with_classical_fallback() {
        let groups: Vec<_> = transport_crypto().kx_groups.iter().map(|g| g.name()).collect();
        assert_eq!(groups.first().copied(), Some(rustls::NamedGroup::X25519MLKEM768));
        assert!(groups.contains(&rustls::NamedGroup::X25519));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn pq_only_peer_negotiates_x25519mlkem768_in_both_directions() -> Result<()> {
        let mut pq = aws_lc_rs::default_provider();
        pq.kx_groups = vec![kx_group::X25519MLKEM768];
        let pq = Arc::new(pq);

        let pq_server = bind_loopback(Some(pq.clone())).await?;
        let my_client = bind_loopback(None).await?;
        exchange(&pq_server, &my_client).await?;
        my_client.close().await;
        pq_server.close().await;

        let my_server = bind_loopback(None).await?;
        let pq_client = bind_loopback(Some(pq)).await?;
        exchange(&my_server, &pq_client).await?;
        pq_client.close().await;
        my_server.close().await;
        Ok(())
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn classical_only_peer_connects_in_both_directions() -> Result<()> {
        let mut aws_classical = aws_lc_rs::default_provider();
        aws_classical.kx_groups = vec![kx_group::X25519];
        #[expect(deprecated, reason = "This interoperability test must exercise a classical-only ring peer.")]
        let ring_classical = Arc::new(rustls::crypto::ring::default_provider());

        for classical in [Arc::new(aws_classical), ring_classical] {
            let classical_server = bind_loopback(Some(classical.clone())).await?;
            let my_client = bind_loopback(None).await?;
            exchange(&classical_server, &my_client).await?;
            my_client.close().await;
            classical_server.close().await;

            let my_server = bind_loopback(None).await?;
            let classical_client = bind_loopback(Some(classical)).await?;
            exchange(&my_server, &classical_client).await?;
            classical_client.close().await;
            my_server.close().await;
        }
        Ok(())
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn pq_only_and_classical_only_peers_fail_to_connect() -> Result<()> {
        let mut pq = aws_lc_rs::default_provider();
        pq.kx_groups = vec![kx_group::X25519MLKEM768];
        let pq = Arc::new(pq);

        let mut classical = aws_lc_rs::default_provider();
        classical.kx_groups = vec![kx_group::X25519];
        let classical = Arc::new(classical);

        let pq_server = bind_loopback(Some(pq.clone())).await?;
        let classical_client = bind_loopback(Some(classical.clone())).await?;
        let addr = EndpointAddr::from_parts(pq_server.id(), pq_server.addr().addrs.iter().cloned());
        assert!(classical_client.connect(addr, TEST_ALPN).await.is_err());
        classical_client.close().await;
        pq_server.close().await;

        let classical_server = bind_loopback(Some(classical)).await?;
        let pq_client = bind_loopback(Some(pq)).await?;
        let addr = EndpointAddr::from_parts(classical_server.id(), classical_server.addr().addrs.iter().cloned());
        assert!(pq_client.connect(addr, TEST_ALPN).await.is_err());
        pq_client.close().await;
        classical_server.close().await;
        Ok(())
    }
}
