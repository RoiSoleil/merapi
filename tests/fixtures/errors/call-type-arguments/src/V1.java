import java.util.*;
class V1 { static <T> T s(Object... o) { return null; } static class N<T extends Number> { <Q> N(Q q) { } <Q> N() { } }
 V1() { } <T> V1(int i) { } V1(String s) { this(1); } V1(long s) { V1.<List>s(); }
 void m() { V1.<List>s(); V1.<N<String>>s(); V1.<Map<List, ?>>s(V1.<Set>s()); new <List>V1(1); this.<List>k(); V1.<List[]>s(); new <N<String>>V1(1) { }; }
 <T> void k() { } static class W extends V1 { W(String q) { <List>super(1); } W(int i) { <Set>this(); } <T> W() { } }
}
