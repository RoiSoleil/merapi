enum FE { A, B, C }
class F { static int k; static Integer I = 1; static boolean g() { return false; } static void m(FE e, FE f) { switch (e) { case B: k++; } class L { void q() { switch (f) { case C: k++; } } } new L() { { switch (e) { case A: k++; } } }; } static void n(FE e) { switch (e) { case B: k++; break; case C: k--; case A: } } }
