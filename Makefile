default:
	cargo run

doc:
	cargo doc --no-deps

# Builds the web version again at each change.
web:
	trunk serve --port 8021
