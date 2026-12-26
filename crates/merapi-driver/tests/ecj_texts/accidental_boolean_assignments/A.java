class A {
  void a(boolean b, boolean c, Boolean w) {
    if (b = c) { } while (b = true) { b = false; } boolean d = (b = c) ? b : c;
    if ((b = c)) { } if (w = c) { } if (b = w) { } if (b |= c) { } if (!(b = c)) { } if ((b = c) && c) { }
    for (; b = c; ) { } do { } while (b = c); assert b = c; boolean k = b = c ? 1 == 1 : c; this.z = b; if (this.z = b) { }
  }
  boolean z;
}
