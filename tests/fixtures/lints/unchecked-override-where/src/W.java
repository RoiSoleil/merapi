import java.util.*;
interface S { <T> List<T> make(Class<T> c); }
class B implements S { public <T> List make(Class<T> c) { return null; } }
interface I { List<String> get(); }
class C<E extends List> implements I { public E get() { return null; } }
interface J<X> { List<X> one(); }
class D<Y> implements J<Y> { public List one() { return null; } }
class F<Z> { Z z; }
interface K { List<String> two(Object o); }
class G<W extends List> implements K { public W two(Object o) { return null; } }
