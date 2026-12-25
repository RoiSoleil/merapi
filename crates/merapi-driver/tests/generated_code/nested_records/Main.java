package nested_records;
public class Main { record B(byte b, short s) { } record I(int b, int s) { }
 static int a(Object o) { return switch (o) { case B(byte b, short s) when b == s -> 1; case B(byte b, short s) when b > s -> 2; case B(var b, var s) -> 3; default -> 99; }; }
 static int b(Object o) { return switch (o) { case B(byte b, short s) when b == s -> 1; case B(byte b, short s) when b > s -> 2; case B(byte b, short s) -> 3; default -> 99; }; }
 static int c(Object o) { return switch (o) { case I(int b, int s) when b == s -> 1; case I(int b, int s) -> 3; default -> 99; }; }
 static int d(Object o) { return switch (o) { case I(int b, int s) when b == s -> 1; case I(var b, var s) -> 3; default -> 99; }; }
 public static void main(String[] x) { for (Object o : new Object[] { new B((byte) 1, (short) 1), new B((byte) 2, (short) 1), new B((byte) 0, (short) 1), new I(1, 1), new I(1, 2), "" }) System.out.println(a(o) + " " + b(o) + " " + c(o) + " " + d(o)); } }
