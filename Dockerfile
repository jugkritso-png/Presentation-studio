# Presentation Studio — รันได้ทุกระบบด้วย Docker (มี LibreOffice, poppler, ffmpeg, ฟอนต์ไทยในตัว)
#   docker build -t presentation-studio .
#   docker run -d -p 3000:3000 -v ps-data:/data --name presentation-studio presentation-studio
FROM rust:1.88-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src src
COPY public public
RUN cargo build --release --locked

FROM debian:bookworm-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      libreoffice-impress poppler-utils ffmpeg ca-certificates \
      fonts-thai-tlwg fonts-noto-core fonts-dejavu-core \
 && rm -rf /var/lib/apt/lists/*
COPY --from=build /src/target/release/presentation-studio /usr/local/bin/presentation-studio
ENV DATA_DIR=/data PORT=3000 HOST=0.0.0.0 NO_BROWSER=1
VOLUME /data
EXPOSE 3000
CMD ["presentation-studio"]
