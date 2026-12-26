class A {
  @interface N { }
  class I implements N { public Class<N> annotationType() { return null; } }
  interface M extends N, Runnable { }
}
