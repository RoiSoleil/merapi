import java.io.*; import java.util.*; import java.util.function.*;
class Sf { interface SS<T> extends Supplier<T>, Serializable { } SS<Object> x = () -> 1; static SS<Object> s = () -> 2; { SS<Object> i = () -> 3; }
 Sf() { } Sf(int i) { this(); } Sf(String s, List<String> l) { SS<Object> z = () -> 4; }
 class In { SS<Object> y = () -> 5; In(long q) { } In(Sf t, int[] u) { } } static class G<T> { SS<Object> y = () -> 6; G(T t) { } }
 record R(int a, String b) { static SS<Object> y = () -> 7; } }
