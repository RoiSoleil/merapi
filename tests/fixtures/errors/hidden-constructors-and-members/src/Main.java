import java.util.*;import java.util.function.*;
class Main { static void a(Object o) { } static void ov(String s) { } static void ov(Integer s) { } static <Q> Q id(Q q) { return q; } static <Q> Q sup(Supplier<Q> s) { return null; }
 <T0> Object m300(boolean b, int i) { new Optional(); return null; }
 <T0> Object m306(boolean b, int i) { ov(new Optional()); return null; }
 <T0> Object m312(boolean b, int i) { Object o = b ? new Optional() : null; return null; }
 <T0> Object m319(boolean b, int i) { Object[] o = { new Optional() }; return null; }
 <T0> Object m380(boolean b, int i) { a(new Optional<String>("a")); return null; }
 <T0> Object m386(boolean b, int i) { Runnable o = () -> { Object z = new Optional<String>("a"); }; return null; }
 <T0> Object m392(boolean b, int i) { Object o = (Object) new Optional<String>("a"); return null; }
 <T0> Object m398(boolean b, int i) { Object o = switch (i) { default -> new Optional<String>("a"); }; return null; }
 <T0> Object m404(boolean b, int i) { int o = new System(); return null; }
 <T0> Object m410(boolean b, int i) { sup(() -> new System()); return null; }
 <T0> Object m416(boolean b, int i) { if (b) return new System(); return null; }
 <T0> Object m422(boolean b, int i) { boolean o = new System() == null; return null; }
 <T0> Object m428(boolean b, int i) { String o = new Math(); return null; }
 <T0> Object m434(boolean b, int i) { Supplier<Object> o = () -> new Math(); return null; }
 <T0> Object m440(boolean b, int i) { (new Math()).nope(); return null; }
 <T0> Object m446(boolean b, int i) { throw new Math(); return null; }
 <T0> Object m452(boolean b, int i) { var o = new Collections(); return null; }
 <T0> Object m458(boolean b, int i) { Object o = id(id(new Collections())); return null; }
 <T0> Object m464(boolean b, int i) { (new Collections()).toString(); return null; }
 <T0> Object m470(boolean b, int i) { String o = "" + new Collections(); return null; }
 <T0> Object m1321(boolean b, int i) { Object o = new Object().clone(); return null; }
 <T0> Object m1327(boolean b, int i) { id(new Object().clone()); return null; }
 <T0> Object m1333(boolean b, int i) { id(b ? new Object().clone() : null); return null; }
 <T0> Object m1339(boolean b, int i) { Object[] o = { new Object().clone() }; return null; }
 <T0> Object m1373(boolean b, int i) { String o = new Runnable(); return null; }
 <T0> Object m1379(boolean b, int i) { Supplier<Object> o = () -> new Runnable(); return null; }
 <T0> Object m1385(boolean b, int i) { (new Runnable()).nope(); return null; }
 <T0> Object m1392(boolean b, int i) { boolean o = new Runnable() == null; return null; }
 <T0> Object m1398(boolean b, int i) { String o = new Override(); return null; }
 <T0> Object m1404(boolean b, int i) { Supplier<Object> o = () -> new Override(); return null; }
 <T0> Object m1410(boolean b, int i) { (new Override()).nope(); return null; }
 <T0> Object m1417(boolean b, int i) { boolean o = new Override() == null; return null; }
 <T0> Object m1423(boolean b, int i) { String o = new T0(); return null; }
 <T0> Object m1429(boolean b, int i) { Supplier<Object> o = () -> new T0(); return null; }
 <T0> Object m1435(boolean b, int i) { (new T0()).nope(); return null; }
 <T0> Object m1442(boolean b, int i) { boolean o = new T0() == null; return null; }
 <T0> Object m1521(boolean b, int i) { var o = new ArrayList<>("a", 1); return null; }
 <T0> Object m1527(boolean b, int i) { Object o = id(id(new ArrayList<>("a", 1))); return null; }
 <T0> Object m1533(boolean b, int i) { (new ArrayList<>("a", 1)).toString(); return null; }
 <T0> Object m1540(boolean b, int i) { throw new ArrayList<>("a", 1); return null; }
 <T0> Object m1546(boolean b, int i) { var o = new Class(); return null; }
 <T0> Object m1552(boolean b, int i) { Object o = id(id(new Class())); return null; }
 <T0> Object m1558(boolean b, int i) { (new Class()).toString(); return null; }
 <T0> Object m1565(boolean b, int i) { throw new Class(); return null; }
 <T0> Object m1597(boolean b, int i) { String o = new Thread().exit(); return null; }
 <T0> Object m1603(boolean b, int i) { Supplier<Object> o = () -> new Thread().exit(); return null; }
 <T0> Object m1624(boolean b, int i) { a(new String<>("a")); return null; }
 <T0> Object m1630(boolean b, int i) { Runnable o = () -> { Object z = new String<>("a"); }; return null; }
 <T0> Object m1636(boolean b, int i) { Object o = (Object) new String<>("a"); return null; }
 <T0> Object m1643(boolean b, int i) { for (Object o : id(new String<>("a"))) { } return null; }
}
