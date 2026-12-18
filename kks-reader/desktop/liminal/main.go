// One user-requested refresh. Connect only to the local open exchange.
// There is no clipboard, history, draft, or capture input to this helper.
package main

import (
	"context"
	"encoding/json"
	"fmt"
	"os"
	"time"

	"github.com/ablative-io/liminal/sdks/liminal-go/service"
)

func refresh() ([]byte, error) {
	ctx, cancel := context.WithTimeout(context.Background(), 6*time.Second)
	defer cancel()
	var request struct {
		Subject string
		Input   json.RawMessage
	}
	if len(os.Args) != 2 {
		return nil, fmt.Errorf("expected widget or directory")
	}
	switch os.Args[1] {
	case "directory":
	case "widget":
		if err := json.NewDecoder(os.Stdin).Decode(&request); err != nil {
			return nil, err
		}
		if request.Subject == "" || !json.Valid(request.Input) {
			return nil, fmt.Errorf("incomplete call")
		}
	default:
		return nil, fmt.Errorf("unknown widget")
	}
	client, err := service.DialTCP(ctx, "127.0.0.1:7900", nil)
	if err != nil {
		return nil, err
	}
	defer client.Close()
	if request.Subject == "" {
		entries, err := client.List(ctx)
		if err != nil {
			return nil, err
		}
		return json.Marshal(entries)
	}
	return client.Call(ctx, request.Subject, request.Input)
}

func main() {
	data, err := refresh()
	if err != nil || len(data) > 512*1024 || !json.Valid(data) {
		os.Exit(1)
	}
	if _, err := os.Stdout.Write(data); err != nil {
		os.Exit(1)
	}
}
