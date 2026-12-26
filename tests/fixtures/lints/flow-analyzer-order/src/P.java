import java.io.*; import java.util.*;
class P {
 String errors; Properties properties; int c, line;
 Properties parse(String s) { return null; }
 void a(String name, Reader reader) throws Exception {
   for (String uri : name.split(",")) { try (Reader inc = new StringReader("x")) { Properties p = parse("u"); for (Enumeration<?> e = p.propertyNames(); e.hasMoreElements();) { String k = (String) e.nextElement(); String v = p.getProperty(k); if (k.equals("z")) errors += v; else properties.setProperty(k, v); } } catch (Exception e) { errors += "" + line; } } }
 void b(String name, Reader reader) throws Exception { try (Reader inc = new StringReader("x")) { Properties p = parse("u"); for (Enumeration<?> e = p.propertyNames(); e.hasMoreElements();) { } } }
 void b2(String name, Reader reader) throws Exception { try (Reader inc = new StringReader("x")) { errors += "x"; } }
 void b3(int c) throws Exception { try (Reader inc = new StringReader("x")) { switch (c) { case 1: errors = ""; case 2: errors = "2"; } } switch (c) { case 1: errors = ""; case 2: errors = "2"; } }
 void b4(String name, Reader reader) throws Exception { prefixes: while (true) { if (name.isEmpty()) name = ""; else break prefixes; } try (Reader inc = new StringReader("x")) { errors += "x"; } }
 static class Q { void b4(int c) throws Exception { switch (c) { case 1: c = 1; case 2: c = 2; } } }
}
