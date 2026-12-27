import java.util.*; import java.util.function.*;
class Supers { static void s() { } void m(List<?> l) { } public boolean equals(Object o) { return true; } static void t(int a) { } private static void p() { } }
class Sub extends Supers { static void s() { } void m(List<? extends Object> l) { super.m(l); } static void t(long a) { } static void p() { } public int hashCode() { return 1; } }
class Sua extends Sub { static void s() { Sub.s(); } void m(List<?> l) { Runnable r = () -> super.m(l); } public String toString() { return ""; } }
abstract class Abs { public abstract boolean equals(Object o); } abstract class Abt { public abstract boolean equals(Object o); public abstract int hashCode(); }
class An { Object o = new Object() { public boolean equals(Object x) { return false; } }; class G<T> { public boolean equals(Object x) { return false; } } } class Cmp implements Comparator<String> { public int compare(String a, String b) { return 0; } public boolean equals(Object x) { return false; } }
interface Ie { boolean equals(Object o); } enum Ee { A { } } record Re(int a) { public boolean equals(Object o) { return true; } } class Pr extends Properties { public synchronized Object compute(Object k, BiFunction<? super Object, ? super Object, ? extends Object> f) { return super.compute(k, f); } public synchronized void putAll(Map<? extends Object, ?> t) { super.putAll(t); } } class In<T> { void a(T t) { } } class Io extends In<String> { void a(String t) { super.a(t); } }
@Deprecated class Old { public void a() { int q = 1; } }
class Older extends Old { public void a() { } }
