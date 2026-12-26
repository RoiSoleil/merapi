import java.util.*;
interface C<T> { <S extends T> Optional<S> a(S e); List<T> b(); <S> List<S> c(S s); }
interface D1 extends C<String> { @SuppressWarnings("unchecked") Optional<String> a(String a); }
interface D2 extends C<String> { @SuppressWarnings("unchecked") List b(); }
interface D3 extends C<String> { @SuppressWarnings("unchecked") List c(Object b); }
@SuppressWarnings("unchecked") interface D4 extends C<String> { Optional<String> a(String a); }
abstract class D5 implements C<String> { @SuppressWarnings("unchecked") public Optional<String> a(String a) { return null; } }
abstract class D6 implements C<String> { @SuppressWarnings("unchecked") public List b() { return null; } }
abstract class D7 implements C<String> { @SuppressWarnings({"unchecked", "rawtypes"}) public List b() { return null; } @SuppressWarnings("unchecked") public List c(Object b) { return null; } }
class E { List<String> f() { return null; } <T> T g(T t) { return t; } }
class E1 extends E { @SuppressWarnings("unchecked") List f() { return null; } @SuppressWarnings("unchecked") Object g(Object o) { return o; } }
class E2 extends E { List f() { return null; } Object g(Object o) { return o; } }
