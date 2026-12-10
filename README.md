# Minimal PC weather station to influxdb bridge

## Hardware

* Bresser 5-in-1 PC (7002571)
* CCLEL C8488 clones
* VID=1941 PID=8021

Very likely also:

* Youshiko YC9388
* Bresser PC 6 in 1
* Garni 935PC
* Ventus W835

Original protocol deciphering work from [`weewx-ws6in1`](https://github.com/BobAtchley/weewx-ws6in1/blob/a969571c2e59ff8a739f16a95ff7404f00e822d2/bin/user/ws6in1.py) with additions and simplifications.

## Mechanism

* Uses `hidraw` kernel driver to access the weather station (load that module and ensure it binds the device, also ensure RW access to the respective `hidraw` character device node)
* Does not need libusb or hidapi
* Configures time and date so that rain quantity reset time is correct
* Writes InfluxDB line protocol to stdout and optionally sends reports via UDP

## Run

Build with `cargo build --locked --release`. For example:

```sh
target/release/c8488 --device /dev/hidraw0 --station weather --target 127.0.0.1:8090
```

Starting the reader sets the station clock. By default it uses local time;
`--timezone` selects a fixed UTC offset in whole hours.

`--verbose` prints raw HID packets and assembled reports to stderr, including
the URL-encoded imperial (0xfb) and slash-separated SI (0xf1) formats.
Only the human-readable SI report (0xfe) feeds the InfluxDB output.
