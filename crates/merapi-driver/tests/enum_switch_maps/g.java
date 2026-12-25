enum GE { A, B, C }
class G { static int k; static Integer I = 1; static boolean g() { return false; } static void m(GE e, GE f) { k = switch ("a") { case "a": yield switch (e) { case C -> 1; default -> 2; }; default: yield switch (f) { case B -> 1; case A -> 3; default -> 2; }; }; } static void n(GE e) { switch (e) { case B: k++; break; case C: k--; case A: } } }
