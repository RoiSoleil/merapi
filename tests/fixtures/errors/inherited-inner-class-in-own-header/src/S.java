class Base<T> {
  class Inner { T value; }
}
class Sub<X extends Sub.Inner> extends Base<String> {
  String get(X x) { return x.value; }
}
