import { Avocado } from "./components/Avocado";
import { Pit } from "./components/Pit";

export default function App() {
  return (
    <div className="widget">
      <Avocado face="normal" />
      {/* Only the element carrying the attribute starts a drag in Tauri v2. */}
      <div className="drag-layer" data-tauri-drag-region />
      <Pit />
    </div>
  );
}
