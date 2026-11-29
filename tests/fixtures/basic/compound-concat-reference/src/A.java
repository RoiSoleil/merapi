public class A {
  public static void main(String[] args) {
    Object[] items = new Object[2];
    items[0] = "(";
    items[0] += "x" + 1;
    items[0] += ")";
    Object o = 1;
    o += "s";
    CharSequence cs = "a";
    cs += "b";
    System.out.println(items[0] + " " + o + " " + cs);
  }
}
