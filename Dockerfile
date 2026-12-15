# Development container for ldlt-theseus.
#
# The crate has no runtime dependencies, so the tests and the replay example
# run fully offline inside the image. Filesystem access and case parsing live
# in the host-side example only; the library core stays no_std.
FROM rust:1.99.1-slim-bookworm

WORKDIR /src

COPY . .

RUN cargo test --offline
RUN cargo run --offline --example maze_replay

CMD ["cargo", "test", "--offline"]
