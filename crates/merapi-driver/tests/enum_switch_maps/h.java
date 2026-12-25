enum HE { A, B, C }
class H { static int k; static Integer I = 1; static boolean g() { return false; } static void m(HE e, HE f) { Integer z = switch (e) { case C -> 1; default -> switch ("a") { case "a": yield switch (f) { case B -> 1; default -> 2; }; default: yield 2; }; }; } static void n(HE e) { switch (e) { case B: k++; break; case C: k--; case A: } } }
