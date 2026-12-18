import java.net.URI;
import java.util.Locale;

/** Table checks of MainActivity's family rule (no domain is written here); tests/test_release_config.py puts the two methods
 * between its family markers in the placeholder below, so this file is not compiled on its own. Exits non-zero on a wrong answer. */
public final class FamilyCheck {
    //METHODS//

    private static void same(Object want, Object got, String what) {
        if (want == null ? got != null : !want.equals(got)) {
            System.err.println("FAIL " + what + ": wanted " + want + ", got " + got);
            System.exit(1);
        }
    }

    public static void main(String[] args) {
        // The website's host comes from RPD_UPSTREAM_URL when it is set; else four made-up labels stand in.
        String env = System.getenv("RPD_UPSTREAM_URL");
        String host = env == null ? null : URI.create(env).getHost();
        if (host == null || familyOf(host) == null) host = String.join(".", "w", "x", "y", "z");
        String family = familyOf(host);
        String suffix = family.substring(family.indexOf('.') + 1);

        same(family, familyOf(host.toUpperCase(Locale.ROOT)), "family ignores case");
        same(null, familyOf(family), "a host one label shorter has none");
        same(null, familyOf("localhost"), "and one label");

        same(true, inFamily(family, "https", "apps." + family, -1), "a sibling");
        same(true, inFamily(family, "https", "apps." + family, 443), "a sibling on 443");
        same(true, inFamily(family, "https", family, -1), "the domain itself");
        same(true, inFamily(family, "https", "a.b." + family, -1), "a deeper subdomain");
        same(false, inFamily(family, "http", "apps." + family, -1), "plain http");
        same(false, inFamily(family, "https", "apps." + family, 8443), "another port");
        same(false, inFamily(family, "https", "evil" + family, -1), "a look-alike without the dot");
        same(false, inFamily(family, "https", family + ".evil", -1), "the family as a prefix");
        same(false, inFamily(family, "https", "apps." + family + ".", -1), "a trailing dot");
        same(false, inFamily(family, "https", suffix, -1), "the parent domain");
        same(false, inFamily(family, "mailto", "apps." + family, -1), "another scheme");
        same(false, inFamily(family, "https", null, -1), "no host");
        same(false, inFamily(null, "https", "apps." + family, -1), "no family");
        System.out.println("family checks passed");
    }
}
