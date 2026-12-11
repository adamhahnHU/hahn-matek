#!/bin/bash
pkill -f "hahn-matek-cli dev-server" ; sleep 1
rm -rf /tmp/claude-0/s/065875346847/scratchpad/data; mkdir -p /tmp/claude-0/s/065875346847/scratchpad/data
nohup /home/user/hahn-matek/target/debug/hahn-matek-cli dev-server --data-dir /tmp/claude-0/s/065875346847/scratchpad/data > /tmp/claude-0/s/065875346847/scratchpad/server.log 2>&1 &
for i in $(seq 1 30); do curl -s -o /dev/null http://127.0.0.1:1430/ && break; sleep 0.5; done
echo reset-done
