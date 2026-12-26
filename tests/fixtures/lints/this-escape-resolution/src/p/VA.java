package p;
public class VA { public VA(java.util.logging.Logger l, Object o) { l.log(null, "a", this); System.out.printf("a", o, o, this); String.format("z", this); if (o == null) System.out.printf("b", this, o, this); take("", this); }
 static void take(String s, Object... o) { }
}
