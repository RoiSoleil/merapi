import java.util.*;
interface Q1<K, V> { List<V> get(Map<K, V> map); }
interface Q2 { ArrayList get(Map map); }
interface Q<K, V> extends Q1<K, V>, Q2 { }
class Eq { void a(Q<String, String> c, Map<String, String> m) { ArrayList<String> s = c.get(m); int i = c.get(m); c.get("x"); } }
