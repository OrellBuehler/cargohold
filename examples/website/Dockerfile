FROM oven/bun:1.4.5 AS panel
WORKDIR /repo
COPY packages/panel packages/panel
COPY examples/website/panel examples/website/panel
RUN cd packages/panel && bun install --frozen-lockfile --production
RUN cd examples/website/panel && bun install --frozen-lockfile
RUN bun packages/panel/build.ts --components examples/website/panel/components.json --out /panel

FROM rust:1.101-slim-trixie AS builder
ARG FEATURES=""
WORKDIR /repo
COPY . .
COPY --from=panel /panel /panel
RUN CARGOHOLD_PANEL_DIR=/panel \
  cargo build --release --locked -p website --features "$FEATURES" && mkdir media

FROM gcr.io/distroless/cc-debian13:nonroot
WORKDIR /app
COPY --from=builder /repo/target/release/website /usr/local/bin/
COPY --from=builder --chown=nonroot:nonroot /repo/media ./media
EXPOSE 3000
ENTRYPOINT ["website"]
CMD ["start"]
