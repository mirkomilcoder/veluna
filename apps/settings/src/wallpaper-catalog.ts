// The gallery: Veluna's own pictures. The window shows these small previews;
// the originals come with the program.
import preview1 from "./assets/wallpapers/desktop-01.jpg";
import preview2 from "./assets/wallpapers/desktop-02.jpg";
import preview3 from "./assets/wallpapers/desktop-03.jpg";
import preview4 from "./assets/wallpapers/desktop-04.jpg";
import preview5 from "./assets/wallpapers/desktop-05.jpg";
import preview6 from "./assets/wallpapers/desktop-06.jpg";
import preview7 from "./assets/wallpapers/desktop-07.jpg";
import preview8 from "./assets/wallpapers/desktop-08.jpg";

export const WALLPAPERS = [
  { id: 1, preview: preview1, width: 400, height: 225 },
  { id: 2, preview: preview2, width: 400, height: 225 },
  { id: 3, preview: preview3, width: 400, height: 225 },
  { id: 4, preview: preview4, width: 400, height: 225 },
  { id: 5, preview: preview5, width: 400, height: 225 },
  { id: 6, preview: preview6, width: 400, height: 225 },
  { id: 7, preview: preview7, width: 400, height: 225 },
  { id: 8, preview: preview8, width: 400, height: 225 },
] as const;
