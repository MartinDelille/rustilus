default:
	cargo run

doc:
	cargo doc --no-deps

# Builds the web version again at each change. Other devices on the local
# network, such as a phone, can open it too.
web:
	trunk serve --release --address 0.0.0.0 --port 8021

# Builds faster than "make web", but the game is too slow for a phone.
web-debug:
	trunk serve --address 0.0.0.0 --port 8021
