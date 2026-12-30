import java.util.*;
class A { static abstract class Foo<C> { static <C> void doit(List<Foo<C>> w) { doit(w.toArray(new Foo[1])); } static <C> void doit(Foo<C>... w) {} } }
