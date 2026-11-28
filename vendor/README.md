# Vendored crates

## lightyear_udp 0.31.0

A copy of the crate from crates.io (MIT OR Apache-2.0), used through `[patch.crates-io]`, with one
change in `src/endpoint.rs`, marked "Sukid patch": the endpoint forgets a remote address when its
link goes away. Upstream never does for an address that stays silent, and walks the whole table on
every frame, so junk datagrams from many addresses slowed the server down for good.

When upgrading Lightyear: drop this copy if upstream fixed it, or copy the new version and apply
the patch again. The end-to-end test fails without it. `git log -p vendor/` shows the change.
