import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
import "./App.css";

type GlobalKeyInput = {
  text: string;
};

function App() {
  const displayRef = useRef<HTMLHeadingElement>(null);
  const [displayText, setDisplayText] = useState("A");

  useLayoutEffect(() => {
    const display = displayRef.current;

    if (!display) {
      return;
    }

    const { width, height } = display.getBoundingClientRect();
    const window = getCurrentWindow();

    window.setSize(new LogicalSize(Math.ceil(width), Math.ceil(height)));
    window.center();
  }, [displayText]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;

    listen<GlobalKeyInput>("global-key-input", (event) => {
      setDisplayText(event.payload.text);
    }).then((unsubscribe) => {
      unlisten = unsubscribe;
    });

    return () => {
      unlisten?.();
    };
  }, []);

  return (
    <div className="container">
      <h1 ref={displayRef} className="blue-title" tabIndex={0}>
        {displayText}
      </h1>
    </div>
  );
}

export default App;
