package p;
public class MC {
  private final String address = "[memory:@%x]".formatted(System.identityHashCode(MC.this));
  private final String a2 = q("x", MC.this);
  static String q(String s, Object o) { return s; }
  public MC(int a) { this(a, null); } public MC(int a, String b) { this(a, b, 1); } public MC(int a, String b, int c) { super(); }
}
