FROM rust:1.101-slim-trixie AS builder
ARG FEATURES=""
WORKDIR /app
COPY . .
RUN CARGOHOLD_PANEL_DIR=/app/target/cargohold-panel/dist \
  cargo build --release --locked --features "$FEATURES" && mkdir media

FROM gcr.io/distroless/cc-debian13:nonroot
WORKDIR /app
COPY --from=builder /app/target/release/cargohold-template /usr/local/bin/
COPY --from=builder --chown=nonroot:nonroot /app/media ./media
EXPOSE 3000
ENTRYPOINT ["cargohold-template"]
CMD ["start"]
