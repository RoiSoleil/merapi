import sun.security.jca.ProviderList;
import sun.security.jca.Providers;

class A {
  Object m() {
    ProviderList l = Providers.getProviderList();
    return l;
  }

  sun.misc.Unsafe u;
}
