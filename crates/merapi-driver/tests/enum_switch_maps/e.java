enum EE { A, B, C }
class E { static int k; static Integer I = 1; static boolean g() { return false; } static void m(EE e, EE f) { try { switch (e) { case B: k++; } } finally { switch (f) { case C: k++; } } k++; switch (e) { case A: k++; } } static void n(EE e) { switch (e) { case B: k++; break; case C: k--; case A: } } }
