package object_references;
import java.util.function.*; import java.io.*;
public class Main { interface I1 { String toString(); boolean equals(Object o); } interface I2 { int hashCode(); } interface I3 { } static class R implements I1, I2, I3 { public int hashCode() { return 4; } }
 interface SS extends Supplier<Object>, Serializable { }
 static <T extends I1 & I2> void a(T t) { Supplier<Object> s = t::hashCode, u = t::toString; Predicate<Object> e = t::equals; SS z = t::hashCode; Supplier<Object> c = t::getClass; }
 static <T extends I2 & I1> void b(T t) { Supplier<Object> s = t::hashCode, u = t::toString; Predicate<Object> e = t::equals; SS z = t::toString; Supplier<Object> c = t::getClass; }
 static <T extends I2> void c(T t) { Supplier<Object> s = t::hashCode, u = t::toString; Predicate<Object> e = t::equals; Supplier<Object> c = t::getClass; }
 static <T extends R & I1> void d(T t) { Supplier<Object> s = t::hashCode, u = t::toString; Predicate<Object> e = t::equals; }
 static void e(boolean x, R r) { var v = x ? (I1 & I2) r : (I1 & I2) r; Supplier<Object> s = v::hashCode, u = v::toString; Predicate<Object> e = v::equals; Supplier<Object> c = v::getClass; }
 static <T extends I3 & I2> void f(T t) { Supplier<Object> s = t::hashCode, u = t::toString; Predicate<Object> e = t::equals; }
 public static void main(String[] x) { a(new R()); b(new R()); c(new R()); d(new R()); e(true, new R()); f(new R()); } }
