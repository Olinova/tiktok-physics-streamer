import socket
import json
import time

# Configuration
RUST_GAME_HOST = '127.0.0.1'
RUST_GAME_PORT = 7878

class GameConnection:
    def __init__(self):
        self.socket = None
        self.connect()

    def connect(self):
        try:
            self.socket = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
            self.socket.connect((RUST_GAME_HOST, RUST_GAME_PORT))
            print("Successfully connected to Rust game engine.")
        except ConnectionRefusedError:
            print("Error: Could not connect to the Rust game. Retrying...")
            time.sleep(3)
            self.connect()

    def send_event(self, event_data):
        """Sends a serialized JSON event (NDJSON format) to the Rust game."""
        if not self.socket:
            self.connect()

        # Events must be separated by a newline for the Rust BufReader
        message = json.dumps(event_data).encode('utf-8') + b'\n'
        try:
            self.socket.sendall(message)
            print(f"Sent event: {event_data}")
        except (BrokenPipeError, ConnectionResetError):
            print("Connection lost. Reconnecting...")
            self.socket = None
            self.connect()
            self.send_event(event_data) # Retry sending

# Example usage: Simulating gifts
def simulate_events(connection):
    time.sleep(5)
    # Gift: Rose (GrantShield)
    connection.send_event({
        "event_type": "GrantShield",
        "target_blob_id": 1
    })

    time.sleep(2)
    # Likes (BoostIntensity)
    connection.send_event({
        "event_type": "BoostIntensity",
        "amount": 150.0
    })

    time.sleep(5)
     # Gift: Nuke
    connection.send_event({
        "event_type": "ArenaEvent",
        "hazard_type": "Nuke"
    })

if __name__ == "__main__":
    print("Starting Python Interaction Layer...")
    conn = GameConnection()
    # In a real application, this script would connect to the TikTok API.
    simulate_events(conn)