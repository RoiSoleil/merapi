enum A { X, Y; static final int K = 1;
 interface T { A Q = A.X; A.T Z = null; int I = 1; }
 void m(A a, int i, String s, Object o, java.util.List<String> l) {
  switch (a) { case B.X: }
  switch (a) { case B.C.X: }
  switch (a) { case b.c.X: }
  switch (a) { case A.W: }
  switch (a) { case A.X: }
  switch (a) { case a.X: }
  switch (a) { case T.Q: }
  switch (a) { case T.R: }
  switch (a) { case W: }
  switch (a) { case java.lang.String: }
  switch (a) { case java.lang.Strin: }
  switch (a) { case A.T: }
  switch (i) { case B.X: }
  switch (i) { case A.K: }
  switch (i) { case A.W: }
  switch (i) { case W: }
  switch (i) { case T.I: break; case java.util.Nope.I: }
  switch (i) { case A.T: }
  switch (s) { case B.X: }
  switch (o) { case B.X: break; default: }
  switch (o) { case B.C.X -> { } default -> { } }
  int r = switch (a) { case X -> 1; case B.Y -> 2; default -> 3; };
 }
}
