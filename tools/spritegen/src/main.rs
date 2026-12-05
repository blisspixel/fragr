//! Command line front end for sprite generation.
//!
//! The default is to price a run and generate nothing. Spending requires typing
//! a cap, and the cap is checked against the whole priced run before the first
//! image is requested.

use std::io::Read as IoRead;
use std::io::Write as IoWrite;
use std::path::PathBuf;
use std::time::Duration;

use clap::{Parser, Subcommand};
use localexception_spritegen::reduce::{
    nearest_upscale, parse_hex, reduce_file, ChromaKey, Palette, Reduction,
};
use localexception_spritegen::{
    check_budget, estimate, parse_spec, read_dotenv_credential, Error, Frame, Method, Request,
    Response, Spec, Transport,
};
use tracing_subscriber::EnvFilter;

#[derive(Parser, Debug)]
#[command(
    name = "localexception-spritegen",
    version = env!("LOCALEXCEPTION_CLI_VERSION"),
    about = "Developer-only image and model asset production for Local Exception"
)]
struct Cli {
    /// Ignored dotenv file holding image and model service credentials.
    #[arg(long, global = true, default_value = ".env")]
    env_file: PathBuf,

    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Retain a historical model credit hold locally, without inventing a task.
    MeshyHold {
        #[arg(long)]
        credits: u64,
        #[arg(long)]
        reason: String,
    },
    /// Check live model API credits without generating or uploading.
    MeshyCheck {
        #[arg(long, default_value_t = 0)]
        required_credits: u64,
        /// Account's existing model output directory, to include pending holds.
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        report: Option<PathBuf>,
    },
    /// Generate model candidates within explicit credit and dollar ceilings.
    MeshyGen {
        #[arg(long)]
        spec: PathBuf,
        #[arg(long)]
        max_credits: u64,
        #[arg(long)]
        max_spend_usd: Option<f64>,
    },
    /// Check API credentials and estimate access. Never generates or uploads.
    ApiCheck {
        /// Raw JSON probes with model API paths and exact params. Defaults to the documented Soul estimate example.
        #[arg(long)]
        spec: Option<PathBuf>,
        /// Optional JSON receipt. Existing files are never overwritten.
        #[arg(long)]
        report: Option<PathBuf>,
    },
    /// Attach a verified status endpoint to a reserved or accepted local request.
    Recover {
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        frame_id: String,
        #[arg(long)]
        request_id: String,
    },
    /// Upload a local keeper so a spec can pass it in `image_urls`. Free.
    Upload {
        /// PNG, JPEG or WebP image to upload.
        #[arg(long)]
        file: PathBuf,
        /// Directory whose `references.jsonl` records the public URL.
        #[arg(long)]
        out: PathBuf,
    },
    /// Price a spec and generate nothing.
    Price {
        #[arg(long)]
        spec: PathBuf,
        /// Only frames whose id contains this.
        #[arg(long)]
        only: Option<String>,
    },
    /// Generate. Refuses without a cap, and refuses if the priced run exceeds it.
    Gen {
        #[arg(long)]
        spec: PathBuf,
        #[arg(long)]
        only: Option<String>,
        /// Dollar ceiling for this run. Required, and itself capped.
        #[arg(long)]
        max_spend_usd: Option<f64>,
        /// Print the prompt for each frame before sending it.
        #[arg(long)]
        show_prompts: bool,
    },
    /// Print the assembled prompt for each frame. Costs nothing, sends nothing.
    Prompts {
        #[arg(long)]
        spec: PathBuf,
        #[arg(long)]
        only: Option<String>,
    },
    /// Turn generated pictures into sprites. Local, free, no network.
    Reduce {
        /// Input PNG, or a directory of them.
        #[arg(long)]
        input: PathBuf,
        /// Where the sprites go.
        #[arg(long)]
        out: PathBuf,
        /// Target height in pixels.
        #[arg(long, default_value_t = 128)]
        height: u32,
        /// Palette JSON to quantise to. Omit to keep the generated colours.
        #[arg(long)]
        palette: Option<PathBuf>,
        /// Do not trim to the alpha bounding box first.
        #[arg(long)]
        no_trim: bool,
        /// Keep soft edges instead of forcing alpha fully on or off.
        #[arg(long)]
        soft_alpha: bool,
        /// Exact flat background RGB hex to remove from image edges before trim.
        #[arg(long, value_parser = parse_hex)]
        matte: Option<[u8; 3]>,
        /// Painted chroma-key RGB hex to remove everywhere, matched in L*a*b*.
        #[arg(long, value_parser = parse_hex)]
        key: Option<[u8; 3]>,
        /// Largest L*a*b* distance from the key still treated as background.
        #[arg(long, default_value_t = 45.0)]
        key_tolerance: f32,
        /// Source pixels of blended fringe removed around keyed areas.
        #[arg(long, default_value_t = 2)]
        key_erode: u32,
        /// Also write a nearest-neighbour upscale by this factor, for looking at.
        #[arg(long)]
        preview_scale: Option<u32>,
    },
}

/// The real network.
struct HttpTransport {
    client: reqwest::blocking::Client,
    meshy: bool,
}

impl HttpTransport {
    fn new() -> Result<Self, Error> {
        reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(120))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map(|client| HttpTransport {
                client,
                meshy: false,
            })
            .map_err(|e| Error::Transport(e.to_string()))
    }
}

impl Transport for HttpTransport {
    fn send(&self, credential: &str, request: &Request) -> Result<Response, Error> {
        let authorization = if self.meshy {
            localexception_spritegen::meshy::validate_api_url(&request.url)?;
            format!("Bearer {credential}")
        } else {
            localexception_spritegen::validate_api_url(&request.url)?;
            format!("Key {credential}")
        };
        let mut builder = match request.method {
            Method::Get => self.client.get(&request.url),
            Method::Post => self.client.post(&request.url),
        }
        .header("Authorization", authorization);
        if let Some(body) = &request.body {
            builder = builder
                .header("Content-Type", "application/json")
                .body(body.clone());
        }
        let response = builder
            .send()
            .map_err(|e| Error::Transport(e.to_string()))?;
        let status = response.status().as_u16();
        let retry_after_seconds = response
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<u64>().ok());
        let bytes = read_bounded(response, 4 * 1024 * 1024)?;
        let body = String::from_utf8(bytes).map_err(|e| Error::Transport(e.to_string()))?;
        Ok(Response {
            retry_after_seconds,
            status,
            body,
        })
    }

    fn download(&self, url: &str) -> Result<Vec<u8>, Error> {
        localexception_spritegen::validate_download_url(url)?;
        let response = self
            .client
            .get(url)
            .send()
            .map_err(|e| Error::Transport(e.to_string()))?;
        if !response.status().is_success() {
            return Err(Error::Api {
                status: response.status().as_u16(),
                body: format!("downloading {url}"),
            });
        }
        read_bounded(response, if self.meshy { 64 } else { 32 } * 1024 * 1024)
    }

    fn put(&self, url: &str, headers: &[(String, String)], body: Vec<u8>) -> Result<u16, Error> {
        localexception_spritegen::validate_download_url(url)?;
        let mut builder = self.client.put(url);
        for (name, value) in headers {
            builder = builder.header(name.as_str(), value.as_str());
        }
        let response = builder
            .body(body)
            .send()
            .map_err(|e| Error::Transport(e.to_string()))?;
        Ok(response.status().as_u16())
    }
}

fn read_bounded(reader: impl IoRead, limit: u32) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::new();
    reader
        .take(u64::from(limit) + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| Error::Transport(e.to_string()))?;
    if bytes.len() > limit as usize {
        return Err(Error::Transport(format!("response exceeds {limit} bytes")));
    }
    Ok(bytes)
}

fn select<'a>(spec: &'a Spec, only: &Option<String>) -> Vec<&'a Frame> {
    match only {
        Some(pattern) => spec
            .frames
            .iter()
            .filter(|f| f.id.contains(pattern.as_str()))
            .collect(),
        None => spec.frames.iter().collect(),
    }
}

fn load(path: &PathBuf) -> Result<Spec, Error> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| Error::Io(format!("could not read {}: {e}", path.display())))?;
    parse_spec(&text)
}

/// Price every selected frame and print the table.
fn price_run(
    transport: &dyn Transport,
    credential: &str,
    spec: &Spec,
    frames: &[&Frame],
    out: &mut dyn IoWrite,
) -> Result<f64, Error> {
    let mut total = 0.0;
    for frame in frames {
        let usd = estimate(transport, credential, &spec.model, frame)?;
        total += usd;
        writeln!(out, "  {:<28} ${usd:.4}", frame.id).map_err(|e| Error::Io(e.to_string()))?;
    }
    Ok(total)
}

/// Append an uploaded reference to `<out>/references.jsonl`, so the URL a
/// spec cites can be traced to the local keeper it came from.
fn record_reference(
    out: &std::path::Path,
    name: &str,
    uploaded: &localexception_spritegen::upload::Uploaded,
) -> Result<(), Error> {
    std::fs::create_dir_all(out).map_err(|e| Error::Io(e.to_string()))?;
    let line = serde_json::json!({
        "file": name,
        "bytes": uploaded.bytes,
        "content_type": uploaded.content_type,
        "public_url": uploaded.public_url,
    });
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(out.join("references.jsonl"))
        .map_err(|e| Error::Io(e.to_string()))?;
    writeln!(file, "{line}").map_err(|e| Error::Io(e.to_string()))?;
    file.sync_all().map_err(|e| Error::Io(e.to_string()))
}

fn run(cli: Cli) -> Result<(), Error> {
    let out_stream = &mut std::io::stdout();

    match &cli.command {
        Cmd::MeshyHold { credits, reason } => {
            localexception_spritegen::meshy::retain_external_hold(
                &localexception_spritegen::meshy::account_hold_for_credentials(&cli.env_file)?,
                *credits,
                reason,
            )?;
            writeln!(
                out_stream,
                "retained {credits} external model credits; no API request"
            )
            .map_err(|e| Error::Io(e.to_string()))
        }
        Cmd::MeshyCheck {
            required_credits,
            out,
            report,
        } => {
            let mut receipt = report
                .as_ref()
                .map(|path| {
                    std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(path)
                        .map_err(|_| Error::Io("could not create new model-check report".into()))
                })
                .transpose()?;
            let ledger = out
                .as_ref()
                .map(|path| localexception_spritegen::ledger::Ledger::open(path))
                .transpose()?;
            let key = localexception_spritegen::meshy::read_credential(&cli.env_file)?;
            let mut transport = HttpTransport::new()?;
            transport.meshy = true;
            let result = localexception_spritegen::meshy::check(
                &transport,
                &key,
                *required_credits,
                ledger.as_ref(),
                &localexception_spritegen::meshy::account_hold_for_credentials(&cli.env_file)?,
            )?;
            let json = serde_json::to_string_pretty(&result)
                .map_err(|_| Error::Io("model report serialization failed".into()))?;
            if let Some(file) = receipt.as_mut() {
                writeln!(file, "{json}").map_err(|e| Error::Io(e.to_string()))?;
                file.sync_all().map_err(|e| Error::Io(e.to_string()))?;
            }
            writeln!(out_stream, "{json}").map_err(|e| Error::Io(e.to_string()))?;
            if !result.sufficient {
                return Err(Error::Budget("insufficient available model credits".into()));
            }
            Ok(())
        }
        Cmd::MeshyGen {
            spec,
            max_credits,
            max_spend_usd,
        } => {
            check_budget(0.0, *max_spend_usd)?;
            localexception_spritegen::meshy::check_credit_cap(*max_credits)?;
            let bytes = read_bounded(
                std::fs::File::open(spec)
                    .map_err(|_| Error::Io("could not open model spec".into()))?,
                256 * 1024,
            )?;
            let text = String::from_utf8(bytes)
                .map_err(|_| Error::Spec("model spec must be UTF-8".into()))?;
            let mut spec = localexception_spritegen::meshy::parse_spec(&text)?;
            spec.bind_account(&cli.env_file)?;
            let key = localexception_spritegen::meshy::read_credential(&cli.env_file)?;
            let mut transport = HttpTransport::new()?;
            transport.meshy = true;
            localexception_spritegen::meshy::generate(
                &transport,
                &key,
                &spec,
                *max_credits,
                *max_spend_usd,
                out_stream,
                &mut |delay| std::thread::sleep(delay),
            )
        }
        Cmd::ApiCheck { spec, report } => {
            let spec = match spec {
                Some(path) => {
                    let file = std::fs::File::open(path)
                        .map_err(|_| Error::Io("could not open API-check specification".into()))?;
                    let bytes = read_bounded(
                        file,
                        localexception_spritegen::api_check::MAX_SPEC_BYTES as u32,
                    )?;
                    let text = String::from_utf8(bytes)
                        .map_err(|_| Error::Spec("API-check specification must be UTF-8".into()))?;
                    localexception_spritegen::api_check::parse_spec(&text)?
                }
                None => localexception_spritegen::api_check::default_spec(),
            };
            // Refuse an existing report before loading credentials or making calls.
            let mut receipt = match report {
                Some(path) => Some(
                    std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(path)
                        .map_err(|_| Error::Io("could not create new API-check report".into()))?,
                ),
                None => None,
            };
            let credential = read_dotenv_credential(&cli.env_file)?;
            let result = localexception_spritegen::api_check::check(
                &HttpTransport::new()?,
                &credential,
                &spec,
            )?;
            let json = serde_json::to_string_pretty(&result)
                .map_err(|_| Error::Io("could not serialize API-check report".into()))?;
            if let Some(file) = receipt.as_mut() {
                writeln!(file, "{json}")
                    .map_err(|_| Error::Io("could not write API-check report".into()))?;
                file.sync_all()
                    .map_err(|_| Error::Io("could not sync API-check report".into()))?;
            }
            writeln!(out_stream, "{json}").map_err(|e| Error::Io(e.to_string()))?;
            if !result.credentials_verified_by_estimate {
                return Err(Error::Transport(
                    "no probe returned a valid estimate; see the report".into(),
                ));
            }
            Ok(())
        }
        Cmd::Recover {
            out,
            frame_id,
            request_id,
        } => {
            let mut ledger = localexception_spritegen::ledger::Ledger::open(out)?;
            ledger.recover(frame_id, request_id)?;
            writeln!(
                out_stream,
                "request attached locally; rerun gen to poll and download, without resubmitting"
            )
            .map_err(|e| Error::Io(e.to_string()))
        }
        Cmd::Prompts { spec, only } => {
            let spec = load(spec)?;
            for frame in select(&spec, only) {
                writeln!(out_stream, "--- {} ---\n{}\n", frame.id, frame.prompt())
                    .map_err(|e| Error::Io(e.to_string()))?;
            }
            Ok(())
        }

        Cmd::Reduce {
            input,
            out,
            height,
            palette,
            no_trim,
            soft_alpha,
            matte,
            key,
            key_tolerance,
            key_erode,
            preview_scale,
        } => {
            let palette = match palette {
                Some(path) => {
                    let text = std::fs::read_to_string(path).map_err(|e| {
                        Error::Io(format!("could not read {}: {e}", path.display()))
                    })?;
                    Some(Palette::from_json(&text)?)
                }
                None => None,
            };
            let settings = Reduction {
                height: *height,
                trim: !no_trim,
                palette,
                harden_alpha: !soft_alpha,
                matte: *matte,
                key: key.map(|colour| ChromaKey {
                    colour,
                    tolerance: *key_tolerance,
                    erode: *key_erode,
                }),
            };

            let inputs: Vec<PathBuf> = if input.is_dir() {
                let mut found: Vec<PathBuf> = std::fs::read_dir(input)
                    .map_err(|e| Error::Io(e.to_string()))?
                    .filter_map(Result::ok)
                    .map(|entry| entry.path())
                    .filter(|path| {
                        path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                            matches!(
                                e.to_ascii_lowercase().as_str(),
                                "png" | "jpg" | "jpeg" | "webp"
                            )
                        })
                    })
                    .collect();
                found.sort();
                found
            } else {
                vec![input.clone()]
            };

            if inputs.is_empty() {
                return Err(Error::Io(format!("no images in {}", input.display())));
            }

            for path in &inputs {
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("sprite");
                let target = out.join(format!("{stem}.png"));
                let (w, h) = reduce_file(path, &target, &settings)?;
                writeln!(out_stream, "  {stem:<28} {w}x{h}")
                    .map_err(|e| Error::Io(e.to_string()))?;

                if let Some(factor) = preview_scale {
                    let reduced = image::open(&target)
                        .map_err(|e| Error::Io(e.to_string()))?
                        .to_rgba8();
                    let preview = nearest_upscale(&reduced, *factor);
                    let preview_path = out.join(format!("{stem}_preview.png"));
                    preview
                        .save(&preview_path)
                        .map_err(|e| Error::Io(e.to_string()))?;
                }
            }
            Ok(())
        }

        Cmd::Upload { file, out } => {
            let name = file
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or_else(|| Error::Spec(format!("{} has no file name", file.display())))?
                .to_string();
            let content_type = localexception_spritegen::upload::content_type_for(&name)?;
            let bytes = std::fs::read(file)
                .map_err(|e| Error::Io(format!("could not read {}: {e}", file.display())))?;
            let credential = read_dotenv_credential(&cli.env_file)?;
            let transport = HttpTransport::new()?;
            let uploaded = localexception_spritegen::upload::upload_reference(
                &transport,
                &credential,
                content_type,
                bytes,
            )?;
            record_reference(out, &name, &uploaded)?;
            writeln!(out_stream, "{name} {}", uploaded.public_url)
                .map_err(|e| Error::Io(e.to_string()))
        }

        Cmd::Price { spec, only } => {
            let credential = read_dotenv_credential(&cli.env_file)?;
            let spec = load(spec)?;
            let frames = select(&spec, only);
            let transport = HttpTransport::new()?;
            writeln!(out_stream, "model {}", spec.model).map_err(|e| Error::Io(e.to_string()))?;
            let total = price_run(&transport, &credential, &spec, &frames, out_stream)?;
            writeln!(
                out_stream,
                "\n{} frames, ${total:.4}. Nothing was generated.",
                frames.len()
            )
            .map_err(|e| Error::Io(e.to_string()))?;
            Ok(())
        }

        Cmd::Gen {
            spec,
            only,
            max_spend_usd,
            show_prompts,
        } => {
            check_budget(0.0, *max_spend_usd)?;
            let credential = read_dotenv_credential(&cli.env_file)?;
            let spec = load(spec)?;
            let selected = select(&spec, only);
            let transport = HttpTransport::new()?;
            localexception_spritegen::generation::generate(
                &transport,
                &credential,
                &spec,
                &selected,
                localexception_spritegen::generation::Options {
                    max_spend_usd: *max_spend_usd,
                    show_prompts: *show_prompts,
                },
                out_stream,
                &mut |delay| std::thread::sleep(delay),
            )
        }
    }
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    if let Err(err) = run(Cli::parse()) {
        eprintln!("localexception-spritegen: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn model_caps_and_existing_reports_refuse_before_keys_or_network() {
        for args in [
            vec!["meshy-gen", "--spec", "missing", "--max-credits", "150"],
            vec![
                "meshy-gen",
                "--spec",
                "missing",
                "--max-credits",
                "0",
                "--max-spend-usd",
                "3",
            ],
            vec![
                "meshy-gen",
                "--spec",
                "missing",
                "--max-credits",
                "1901",
                "--max-spend-usd",
                "3",
            ],
        ] {
            let mut argv = vec!["localexception-spritegen", "--env-file", "missing-env"];
            argv.extend(args);
            assert!(matches!(run(Cli::parse_from(argv)), Err(Error::Budget(_))));
        }
        let path = std::env::temp_dir().join(format!(
            "localexception-model-report-{}",
            std::process::id()
        ));
        std::fs::write(&path, "preserved").unwrap();
        let cli = Cli::parse_from([
            "localexception-spritegen",
            "--env-file",
            "missing-env",
            "meshy-check",
            "--report",
            path.to_str().unwrap(),
        ]);
        assert!(matches!(run(cli), Err(Error::Io(_))));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "preserved");
        std::fs::remove_file(path).unwrap();
        let mut transport = HttpTransport::new().unwrap();
        transport.meshy = true;
        assert!(transport
            .send(
                "private-key",
                &Request {
                    method: Method::Get,
                    url: "https://api.higgsfield.ai/estimate/test".into(),
                    body: None
                }
            )
            .is_err());
        transport.meshy = false;
        assert!(transport
            .send(
                "private-key",
                &Request {
                    method: Method::Get,
                    url: "https://api.meshy.ai/openapi/v2/balance".into(),
                    body: None
                }
            )
            .is_err());
    }

    #[test]
    fn api_check_rejects_bad_spec_and_existing_receipt_before_loading_credentials() {
        let dir = std::env::temp_dir().join(format!(
            "localexception-api-check-cli-{}",
            std::process::id()
        ));
        std::fs::create_dir(&dir).unwrap();
        let spec = dir.join("spec.json");
        let report = dir.join("report.json");
        std::fs::write(&spec, "bad JSON with secret-value").unwrap();
        let cli = Cli::parse_from([
            "localexception-spritegen",
            "--env-file",
            "missing-env",
            "api-check",
            "--spec",
            spec.to_str().unwrap(),
        ]);
        let error = run(cli).unwrap_err();
        assert!(matches!(error, Error::Spec(_)));
        assert!(!error.to_string().contains("secret-value"));
        std::fs::write(&report, "existing receipt").unwrap();
        let cli = Cli::parse_from([
            "localexception-spritegen",
            "--env-file",
            "missing-env",
            "api-check",
            "--report",
            report.to_str().unwrap(),
        ]);
        assert!(run(cli)
            .unwrap_err()
            .to_string()
            .contains("create new API-check report"));
        assert_eq!(
            std::fs::read_to_string(&report).unwrap(),
            "existing receipt"
        );
        std::fs::remove_file(&report).unwrap();
        std::fs::remove_file(&spec).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn response_limits_reject_oversize_and_propagate_read_failures() {
        assert_eq!(read_bounded(&[1, 2][..], 2).unwrap(), vec![1, 2]);
        assert!(read_bounded(&[1, 2, 3][..], 2).is_err());
        struct Broken;
        impl IoRead for Broken {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("interrupted download"))
            }
        }
        assert!(read_bounded(Broken, 2)
            .unwrap_err()
            .to_string()
            .contains("interrupted download"));
    }

    #[test]
    fn real_http_client_does_not_follow_redirects() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut request = [0; 4096];
            assert!(stream.read(&mut request).unwrap() > 0);
            stream.write_all(b"HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/never\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
        });
        let transport = HttpTransport::new().unwrap();
        let response = transport
            .client
            .get(format!("http://{address}/redirect"))
            .send()
            .unwrap();
        assert_eq!(response.status().as_u16(), 302);
        server.join().unwrap();
        assert!(transport
            .send(
                "unused",
                &Request {
                    method: Method::Get,
                    url: format!("http://{address}/"),
                    body: None
                }
            )
            .is_err());
        assert!(transport.download("file:///local").is_err());
    }

    #[test]
    fn missing_cap_is_refused_before_loading_a_key_or_spec() {
        let cli = Cli::parse_from([
            "localexception-spritegen",
            "--env-file",
            "missing-env",
            "gen",
            "--spec",
            "missing-spec",
        ]);
        assert!(matches!(run(cli), Err(Error::Budget(_))));
    }

    #[test]
    fn recovery_command_needs_no_key_and_updates_only_a_reservation() {
        let dir =
            std::env::temp_dir().join(format!("localexception-recover-cli-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let mut ledger = localexception_spritegen::ledger::Ledger::open(&dir).unwrap();
        let spec = parse_spec(
            r#"{"model":"m","out_dir":"o","frames":[{"id":"tack","subject":"pistol"}]}"#,
        )
        .unwrap();
        ledger
            .record(
                "tack",
                localexception_spritegen::ledger::Event::Reserved {
                    identity: localexception_spritegen::ledger::Identity::new(
                        &spec.model,
                        &spec.frames[0],
                    ),
                    estimated_usd: 0.02,
                },
            )
            .unwrap();
        drop(ledger);
        let args = [
            "localexception-spritegen",
            "--env-file",
            "missing-env",
            "recover",
            "--out",
            dir.to_str().unwrap(),
            "--frame-id",
            "tack",
            "--request-id",
            "r1",
        ];
        run(Cli::parse_from(args)).unwrap();
        assert!(run(Cli::parse_from(args)).is_err());
        let ledger = localexception_spritegen::ledger::Ledger::open(&dir).unwrap();
        assert!(matches!(
            ledger.job("tack").unwrap().stage,
            localexception_spritegen::ledger::Stage::Submitted { .. }
        ));
        drop(ledger);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn upload_records_the_public_url_beside_its_file_name() {
        let dir = std::env::temp_dir().join(format!(
            "localexception-upload-record-{}",
            std::process::id()
        ));
        let uploaded = localexception_spritegen::upload::Uploaded {
            public_url: "https://cdn.example.com/a.png".into(),
            content_type: "image/png".into(),
            bytes: 3,
        };
        record_reference(&dir, "keeper.png", &uploaded).unwrap();
        record_reference(&dir, "second.png", &uploaded).unwrap();
        let text = std::fs::read_to_string(dir.join("references.jsonl")).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        let first: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(first["file"], "keeper.png");
        assert_eq!(first["public_url"], "https://cdn.example.com/a.png");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn upload_refuses_an_unsupported_file_before_reading_a_key() {
        let cli = Cli::parse_from([
            "localexception-spritegen",
            "--env-file",
            "missing-env",
            "upload",
            "--file",
            "reference.gif",
            "--out",
            "unused",
        ]);
        assert!(matches!(run(cli), Err(Error::Spec(_))));
        let cli = Cli::parse_from([
            "localexception-spritegen",
            "--env-file",
            "missing-env",
            "upload",
            "--file",
            "missing-reference.png",
            "--out",
            "unused",
        ]);
        assert!(matches!(run(cli), Err(Error::Io(_))));
    }

    #[test]
    fn reduce_parses_a_chroma_key_with_its_defaults() {
        let cli = Cli::try_parse_from([
            "localexception-spritegen",
            "reduce",
            "--input",
            "a.png",
            "--out",
            "o",
            "--key",
            "ff00ff",
        ])
        .unwrap();
        match cli.command {
            Cmd::Reduce {
                key,
                key_tolerance,
                key_erode,
                ..
            } => {
                assert_eq!(key, Some([255, 0, 255]));
                assert_eq!(key_tolerance, 45.0);
                assert_eq!(key_erode, 2);
            }
            other => panic!("expected reduce, got {other:?}"),
        }
    }

    #[test]
    fn the_real_transport_refuses_to_upload_over_plain_http() {
        let transport = HttpTransport::new().unwrap();
        assert!(transport
            .put("http://storage.example.com/p", &[], vec![1])
            .is_err());
    }

    #[test]
    fn gen_parses_a_cap() {
        let cli = Cli::parse_from([
            "localexception-spritegen",
            "gen",
            "--spec",
            "s.json",
            "--max-spend-usd",
            "0.50",
        ]);
        match cli.command {
            Cmd::Gen { max_spend_usd, .. } => assert_eq!(max_spend_usd, Some(0.50)),
            other => panic!("expected gen, got {other:?}"),
        }
    }

    #[test]
    fn reduce_requires_an_exact_valid_matte_colour() {
        let args = [
            "localexception-spritegen",
            "reduce",
            "--input",
            "sprite.png",
            "--out",
            "out",
            "--matte",
        ];
        for bad in ["", "bone", "fff", "gg0000"] {
            assert!(Cli::try_parse_from(args.into_iter().chain([bad])).is_err());
        }
        let cli = Cli::try_parse_from(args.into_iter().chain(["e8e2d6"])).unwrap();
        match cli.command {
            Cmd::Reduce { matte, .. } => assert_eq!(matte, Some([232, 226, 214])),
            other => panic!("expected reduce, got {other:?}"),
        }
    }

    #[test]
    fn gen_without_a_cap_parses_but_is_refused_later() {
        let cli = Cli::parse_from(["localexception-spritegen", "gen", "--spec", "s.json"]);
        match cli.command {
            Cmd::Gen { max_spend_usd, .. } => {
                assert_eq!(max_spend_usd, None);
                assert!(check_budget(0.01, max_spend_usd).is_err());
            }
            other => panic!("expected gen, got {other:?}"),
        }
    }

    #[test]
    fn prompts_needs_no_credential_and_no_network() {
        let dir = std::env::temp_dir().join("localexception-spritegen-main-prompts");
        std::fs::create_dir_all(&dir).unwrap();
        let spec = dir.join("spec.json");
        std::fs::write(
            &spec,
            r#"{"model":"m","out_dir":"o","frames":[{"id":"tack","subject":"a pistol"}]}"#,
        )
        .unwrap();

        let cli = Cli::parse_from([
            "localexception-spritegen",
            "prompts",
            "--spec",
            spec.to_str().unwrap(),
        ]);
        // No .env exists in the temp directory, so this passing proves the
        // prompt path never reaches for a credential.
        run(cli).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_filters_by_substring() {
        let spec = parse_spec(
            r#"{"model":"m","out_dir":"o","frames":[
                 {"id":"tack_side","subject":"x"},
                 {"id":"rail_side","subject":"y"},
                 {"id":"rail_front","subject":"z"}]}"#,
        )
        .unwrap();
        let picked: Vec<&str> = select(&spec, &Some("rail".to_string()))
            .iter()
            .map(|f| f.id.as_str())
            .collect();
        assert_eq!(picked, vec!["rail_side", "rail_front"]);
        assert_eq!(select(&spec, &None).len(), 3);
    }
}
