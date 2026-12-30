import java.io.*; import java.util.*;
class NarrowerParameters { static abstract class R<X> { public abstract void m(List<String> a) throws IOException; } static abstract class S { public abstract void m(List<String> a) throws IOException; } static abstract class U { public abstract void m(List a) throws IOException; }
 interface Q { default void m(List<String> a) throws InterruptedException { } } interface W { void m(List<String> a) throws InterruptedException; }
 static <T extends R & Q> void d(T t) {
 t.m(null); }
 static <T extends S & Q> void e(T t) {
 t.m(null); }
 static <T extends R<String> & Q> void f(T t) {
 t.m(null); }
 static <T extends U & Q> void g(T t) {
 t.m(null); }
 static <T extends R & W> void h(T t) {
 t.m(null); }
 static <T extends R & Q> void i(T t, List l) {
 t.m(l); }
 static <T extends R & Q> void j(T t, List<String> l) {
 t.m(l); } }
