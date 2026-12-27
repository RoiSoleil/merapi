import java.util.*;
class Checked { static boolean g() { return true; }
 void h() { do { if (g()) break; } while (true); String t = null; if (g()) t = ""; Objects.requireNonNull(t); t.length(); }
 void h1() { do { if (g()) break; } while (true); String t = null; if (g()) t = ""; Objects.requireNonNull(t); System.out.println(); t.length(); }
 void h2() { String t = null; if (g()) t = ""; do { if (g()) break; } while (true); Objects.requireNonNull(t); System.out.println(); t.length(); }
 void h3() { while (g()) { } String t = null; if (g()) t = ""; Objects.requireNonNull(t); t.length(); }
 void h4() { do { if (g()) break; } while (true); String t = null; if (g()) t = ""; Objects.requireNonNull(t, ""); t.length(); }
 int h5() { do { if (g()) break; } while (true); String t = null; if (g()) t = ""; t = Objects.requireNonNull(t); return t.length(); }
}
