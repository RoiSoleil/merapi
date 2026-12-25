import ext.Gone;
class Q {
  @interface Known { int v(); }
  @Known(nope()) int f;
  @Known(-more) int g;
  @Gone(x = nope, y = {1, more}) int d;
  @Gone(@Missing(z = deep)) int e;
  @Gone("a") void a() {}
  class N { @Gone("b") void b() {} }
  void c() { new Object() { @Gone("c") void c() {} }; }
}
class R {
  @interface Known { int v(); }
  @Missing(@Known(nope = 1)) int h;
  @Known(v = 1, w = @Known(x = deep)) int i;
  @Missing({@Known, @Known(@Missing(more))}) int j;
  @Known(new int[] {more}) int k;
  @Known(v = 1, 2) int l;
  @Known(-"a") int m;
  @interface Nested { Known v(); Missing[] w() default {}; }
  @Nested(v = @Override(x = deep)) int n;
  @Missing(R.this) int p;
  @Nested(v = more, w = @Known(x = deep)) int o;
}
