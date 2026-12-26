class Failing { int ff() throws Exception { return 1; } void a(int p) throws java.io.IOException { int q = 1; } void b(int p) throws java.io.IOException { int q = 1; ff(); } void c(int p) throws java.io.IOException { int q = 1; nope(); } void d(int p) { try { } catch (RuntimeException e) { } final int z = 1; z = 2; } }
class FailingStatic { static { Failing.x(); } void a(int p) throws java.io.IOException { int q = 1; } }
class Fh { static { if (true) throw new Exception(); } <X> void a(int p) throws java.io.IOException { int q = 1; } }
