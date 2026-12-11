#!/usr/bin/env python3
"""Build the v697 legacy databases `hydrus import-legacy` must read, and what
the v697 reference reads from them.

hydrus-rs emulates v688 and `hydrus/` stays at v688, but the importer also
accepts databases the v697 client has updated or written. This script needs a
v697 checkout of the reference (not this repository's `hydrus/`):

    git clone --depth 1 --branch v697 https://github.com/hydrusnetwork/hydrus /path/to/hydrus697
    QT_QPA_PLATFORM=offscreen ~/pyenv/bin/python oracle/make_v697_fixtures.py --hydrus697 /path/to/hydrus697

(or set HYDRUS697 instead of passing --hydrus697). The v688 venv runs v697 too.

It writes, under oracle/fixtures/legacy_db/:

* `v688_extended`: `basic` booted by the v688 reference (this repository's
  `hydrus/`) and given what v697 changed the format of: cookies in two
  network sessions (one without an expiry, one with no value, one expired),
  two more registered external calls (a program with string-processed
  inputs, a URL one), and a URL class whose fixed-name parameters have
  default values (one with the wrongly typed default-value processor that
  v688's own version 1 to 2 upgrade leaves).
* `v697_upgraded`: `v688_extended` booted and cleanly shut down by the v697
  client, so it goes through v697's real 688 -> 697 update steps (the session
  containers rewritten as cookie tuples; everything else kept at the version
  it was stored at).
* `v697_resaved`: `v697_upgraded` with the changed objects loaded and saved
  again by v697 at its newest versions (local process calls v3, callable
  sockets v2, URL class parameters v3, session containers v4).
* `v697.expected.json`: the v697 reference's own reading of the changed
  objects in all three (cookie tuples and the cookies it makes of them,
  executable calls, URL class parameters), its upgrades of hand-made old
  objects (`upgrade_vectors`), and the stored type/version of every object.

Each boot is a fresh interpreter (one client per process).
"""

import argparse
import json
import os
import shutil
import sqlite3
import subprocess
import sys
import tarfile
import tempfile

HERE = os.path.dirname( os.path.abspath( __file__ ) )
REPO_ROOT = os.path.dirname( HERE )
OUT_DIR = os.path.join( HERE, 'fixtures', 'legacy_db' )

# fixed so the expectations name them
FIXTURE_PROGRAM_KEY = bytes.fromhex( 'f1' * 32 )
FIXTURE_URL_PROGRAM_KEY = bytes.fromhex( 'f2' * 32 )
FIXTURE_URL_CLASS_KEY = bytes.fromhex( 'f3' * 32 )

NORMALISE_EXAMPLES = [ 'https://example.com/index.php?id=123&page=post', 'https://example.com/index.php?id=123&page=post&lang=fr&s=view' ]

COOKIE_URLS = [ 'https://example.com/gallery/1', 'http://example.com/gallery/1', 'https://www.example.com/', 'https://danbooru.donmai.us/posts' ]

COOKIE_FAR_FUTURE = 2_000_000_000
COOKIE_PAST = 1_500_000_000


def use_reference( hydrus697 ):
    """Import `hydrus` from the v697 checkout (or this repository's v688 one),
    with the oracle driver importable either way."""

    if hydrus697 is not None:

        sys.path.insert( 0, hydrus697 )
        # (the driver puts this repository first unless it is already present)
        sys.path.append( REPO_ROOT )


    sys.path.insert( 0, HERE )

    import hydrus_driver

    return hydrus_driver


def check_version( expected ):

    from hydrus.core import HydrusConstants as HC

    if HC.SOFTWARE_VERSION != expected:

        raise Exception( f'expected the v{expected} reference, got v{HC.SOFTWARE_VERSION} from {HC.__file__}' )



# --- v688: extend `basic` -------------------------------------------------

def extend_688( s ):

    check_version( 688 )

    from hydrus.client import ClientConstants as CC
    from hydrus.client import ClientStrings
    from hydrus.client.executables import ClientExecutableActualCall
    from hydrus.client.executables import ClientExecutableCallables
    from hydrus.client.executables import ClientExecutablePipelines as P
    from hydrus.client.networking import ClientNetworkingContexts
    from hydrus.client.networking import ClientNetworkingSessions
    from hydrus.client.networking import ClientNetworkingURLClass
    from hydrus.core import HydrusConstants as HC

    controller = s.controller

    # cookies
    session_manager = controller.network_engine.session_manager

    example = ClientNetworkingContexts.NetworkContext( CC.NETWORK_CONTEXT_DOMAIN, 'example.com' )
    session = session_manager.GetSession( example )

    ClientNetworkingSessions.AddCookieToSession( session, 'sid', 'abc123', '.example.com', '/', None )
    ClientNetworkingSessions.AddCookieToSession( session, 'pref', 'dark mode', 'example.com', '/gallery', COOKIE_FAR_FUTURE, secure = True, rest = { 'HttpOnly' : None } )
    ClientNetworkingSessions.AddCookieToSession( session, 'flag', None, 'example.com', '/', COOKIE_FAR_FUTURE )
    ClientNetworkingSessions.AddCookieToSession( session, 'old', 'gone', 'example.com', '/', COOKIE_PAST )

    session_manager.SetSessionDirty( example )

    booru = ClientNetworkingContexts.NetworkContext( CC.NETWORK_CONTEXT_DOMAIN, 'danbooru.donmai.us' )
    session = session_manager.GetSession( booru )

    ClientNetworkingSessions.AddCookieToSession( session, 'cf_clearance', 'xyz', '.danbooru.donmai.us', '/', COOKIE_FAR_FUTURE )

    session_manager.SetSessionDirty( booru )

    # external calls
    prefix = ClientStrings.StringProcessor()
    prefix.SetProcessingSteps( [ ClientStrings.StringConverter( conversions = [ ( ClientStrings.STRING_CONVERSION_PREPEND_TEXT, 'sha256:' ) ], example_string = 'abcd' ) ] )

    rules = [
        ClientExecutableActualCall.LocalProcessCallInputParameterProcessingRule( P.PARAMETER_TYPE_FILE_HASH, '%hash%', prefix ),
        ClientExecutableActualCall.LocalProcessCallInputParameterProcessingRule( P.PARAMETER_TYPE_FILE_PATH, '%path%', ClientStrings.StringProcessor() ),
    ]

    call = ClientExecutableActualCall.ExecutableLocalProcessCall( executable_path = '/usr/bin/fixture-viewer', executable_parameter_templates = [ '--hash', '%hash%', '%path%' ], input_parameter_processing_rules = rules )
    call.SetTimeout( 30 )
    call.SetHideTerminal( False )
    call.SetText( False )

    program = ClientExecutableCallables.ClientExecutableCallable( 'fixture viewer', pipeline_type = P.EXECUTABLE_PIPELINE_TYPE_OPEN_EXTERNALLY_SINGLE_FILE, actual_call = call )
    program.SetCallableKey( FIXTURE_PROGRAM_KEY )

    rules = [ ClientExecutableActualCall.LocalProcessCallInputParameterProcessingRule( P.PARAMETER_TYPE_URL, '%url%', ClientStrings.StringProcessor() ) ]

    call = ClientExecutableActualCall.ExecutableLocalProcessCall( executable_path = 'fixture-browser', executable_parameter_templates = [ '--new-tab', '%url%' ], input_parameter_processing_rules = rules )
    call.SetThisIsAPotentiallyLongLivedExternalGuy( True )

    url_program = ClientExecutableCallables.ClientExecutableCallable( 'fixture browser', pipeline_type = P.EXECUTABLE_PIPELINE_TYPE_OPEN_EXTERNALLY_SINGLE_URL, actual_call = call )
    url_program.SetCallableKey( FIXTURE_URL_PROGRAM_KEY )

    executable_manager = controller.executable_manager
    executable_manager.SetCallables( list( executable_manager.GetCallables() ) + [ program, url_program ] )

    # a URL class with defaulted fixed-name parameters
    page = ClientNetworkingURLClass.URLClassParameterFixedName( name = 'page', value_string_match = ClientStrings.StringMatch( match_type = ClientStrings.STRING_MATCH_FIXED, match_value = 'post', example_string = 'post' ) )

    lang = ClientNetworkingURLClass.URLClassParameterFixedName( name = 'lang', value_string_match = ClientStrings.StringMatch( match_type = ClientStrings.STRING_MATCH_ANY, example_string = 'en' ) )
    lang.SetDefaultValue( 'en' )
    upper = ClientStrings.StringProcessor()
    upper.SetProcessingSteps( [ ClientStrings.StringConverter( conversions = [ ( ClientStrings.STRING_CONVERSION_APPEND_TEXT, '-gb' ) ], example_string = 'en' ) ] )
    lang.SetDefaultValueStringProcessor( upper )

    # what v688's own v1 -> v2 upgrade leaves: a StringConverter where a StringProcessor belongs
    view = ClientNetworkingURLClass.URLClassParameterFixedName( name = 's', value_string_match = ClientStrings.StringMatch( match_type = ClientStrings.STRING_MATCH_FIXED, match_value = 'view', example_string = 'view' ) )
    view.SetDefaultValue( 'view' )
    view.SetDefaultValueStringProcessor( ClientStrings.StringConverter() )

    post_id = ClientNetworkingURLClass.URLClassParameterFixedName( name = 'id', value_string_match = ClientStrings.StringMatch( match_type = ClientStrings.STRING_MATCH_FLEXIBLE, match_value = ClientStrings.FLEXIBLE_MATCH_NUMERIC, example_string = '123456' ) )

    url_class = ClientNetworkingURLClass.URLClass(
        'fixture post',
        url_class_key = FIXTURE_URL_CLASS_KEY,
        url_type = HC.URL_TYPE_POST,
        url_domain_mask = ClientNetworkingURLClass.URLDomainMask( raw_domains = [ 'example.com' ] ),
        path_components = [ ( ClientStrings.StringMatch( match_type = ClientStrings.STRING_MATCH_FIXED, match_value = 'index.php', example_string = 'index.php' ), None ) ],
        parameters = [ page, lang, view, post_id ],
        example_url = 'https://example.com/index.php?id=123456&lang=en&page=post&s=view'
    )

    domain_manager = controller.network_engine.domain_manager
    domain_manager.SetURLClasses( list( domain_manager.GetURLClasses() ) + [ url_class ] )


# --- v697: boot (the update), and re-save -------------------------------

def boot_697( s ):

    check_version( 697 )


def resave_697( s ):

    check_version( 697 )

    controller = s.controller

    executable_manager = controller.executable_manager
    executable_manager.SetCallableSockets( list( executable_manager.GetCallableSockets() ) )

    domain_manager = controller.network_engine.domain_manager
    domain_manager.SetURLClasses( list( domain_manager.GetURLClasses() ) )

    session_manager = controller.network_engine.session_manager

    for network_context in session_manager.GetNetworkContexts():

        session_manager.SetSessionDirty( network_context )


    # (all three are saved as the client shuts down)


# --- v697: what the reference reads -------------------------------------

def stored_objects( db_dir ):
    """Every stored object's ( table, type, name, version ), and the raw JSON
    of the ones the expectations read."""

    db = sqlite3.connect( f'file:{os.path.join( db_dir, "client.db" )}?mode=ro', uri = True )

    def text( dump ):

        return dump if isinstance( dump, str ) else bytes( dump ).decode( 'utf-8' )


    listing = []
    raw = { 'sessions' : [] }

    for ( dump_type, version, dump ) in db.execute( 'SELECT dump_type, version, dump FROM json_dumps ORDER BY dump_type;' ):

        listing.append( [ 'json_dumps', dump_type, None, version ] )

        if dump_type in ( 53, 155 ):

            raw[ dump_type ] = ( version, json.loads( text( dump ) ) )



    for ( dump_type, name, version, dump ) in db.execute( 'SELECT dump_type, dump_name, version, dump FROM json_dumps_named ORDER BY dump_type, dump_name;' ):

        listing.append( [ 'json_dumps_named', dump_type, name, version ] )

        if dump_type == 96:

            raw[ 'sessions' ].append( ( name, version, json.loads( text( dump ) ) ) )



    tables = sorted( row[0] for row in db.execute( "SELECT name FROM sqlite_master WHERE type = 'table';" ) )
    db_version = db.execute( 'SELECT version FROM version;' ).fetchone()[0]

    return ( listing, raw, tables, db_version )


def nested_versions( value, out ):
    """( type, version ) of every serialised object nested in a JSON value."""

    if isinstance( value, list ):

        if len( value ) in ( 3, 4 ) and isinstance( value[0], int ) and not isinstance( value[0], bool ) and value[0] >= 0:

            version_index = 2 if len( value ) == 4 and isinstance( value[1], str ) else 1

            if isinstance( value[ version_index ], int ) and not isinstance( value[ version_index ], bool ):

                out.add( ( value[0], value[ version_index ] ) )



        for item in value:

            nested_versions( item, out )



    return out


def read_697( db_dir ):

    import requests

    from hydrus.client.executables import ClientExecutableActualCall
    from hydrus.client.networking import ClientNetworkingSessions
    from hydrus.core import HydrusSerialisable

    context = HydrusSerialisable.DeserialisationContext( True, set(), log_trusted_whitelist_violations = False )

    ( listing, raw, tables, db_version ) = stored_objects( db_dir )

    # sessions: the stored cookies as the reference reads them
    sessions = []

    for ( name, version, info ) in raw[ 'sessions' ]:

        if version < 3:

            tuples = ClientNetworkingSessions.NetworkSessionManagerSessionContainerTupleV1Or2ToV3( version, info )[1]

        else:

            tuples = info[1]


        jar = ClientNetworkingSessions.ConvertSerialisableCookiesToRequestsCookieJar( tuples )

        cookies = [
            {
                'name' : c.name,
                'value' : c.value,
                'domain' : c.domain,
                'path' : c.path,
                'expires' : c.expires,
                'secure' : c.secure,
                'discard' : c.discard,
                'rest' : dict( c._rest ),
            }
            for c in ClientNetworkingSessions.GetCookiesFromRequestsCookieJar( jar )
        ]

        # what a request sends from that jar (requests' own cookie header)
        cookie_headers = {}

        for url in COOKIE_URLS:

            request = requests.Request( 'GET', url ).prepare()
            cookie_headers[ url ] = requests.cookies.get_cookie_header( jar, request )


        network_context = HydrusSerialisable.CreateFromSerialisableTuple( info[0], context )

        sessions.append( {
            'name' : name,
            'stored_version' : version,
            'context_type' : network_context.context_type,
            'context_data' : network_context.context_data,
            'cookie_tuples' : [ list( t ) for t in ClientNetworkingSessions.ConvertRequestsCookieJarToSerialisable( jar ) ],
            'cookies' : cookies,
            'cookie_headers' : cookie_headers,
            'last_touched_time' : info[2] if version >= 4 else None,
        } )


    # executable calls, upgraded by the reference
    ( version, info ) = raw[ 155 ]
    manager = HydrusSerialisable.CreateFromSerialisableTuple( [ 155, version, info ], context )

    calls = []

    for socket in manager.GetCallableSockets():

        actual = socket.GetCall()

        entry = {
            'name' : socket.GetName(),
            'key' : socket.GetCallableKey().hex(),
            'pipeline_type' : socket.GetPipelineType(),
            'call_type' : actual.SERIALISABLE_TYPE,
            'page_parser_name' : socket.GetPageParser().GetName(),
        }

        if isinstance( actual, ClientExecutableActualCall.LocalProcessCall ):

            entry.update( {
                'executable_path' : actual.GetExecutablePath(),
                'parameter_templates' : list( actual.GetExecutableParameterTemplates() ),
                'rules' : [ [ r.parameter_type, r.replacement_string, json.loads( r.string_processor.DumpToString() ) ] for r in actual.GetInputParameterProcessingRules() ],
                'timeout' : actual.GetTimeout(),
                'long_lived' : actual.GetThisIsAPotentiallyLongLivedExternalGuy(),
                'parsable_response_source_type' : actual.GetParsableResponseSourceType(),
                'parsable_response_name' : actual.GetParsableResponseName(),
                'parsable_response_encoding' : actual.GetParsableResponseEncoding(),
                'importable_response_source_type' : actual.GetImportableResponseSourceType(),
                'command_description' : actual.GetCommandDescription(),
            } )


        calls.append( entry )


    # URL class parameters, upgraded by the reference
    url_classes = []

    ( version, info ) = raw[ 53 ]
    # ( gugs, gug keys to display, url classes, ... )
    url_class_list = info[2]

    for ( _, serialised_url_class ) in url_class_list[2]:

        url_class = HydrusSerialisable.CreateFromSerialisableTuple( serialised_url_class, context )

        parameters = []

        for p in url_class._parameters:

            processor = p.GetDefaultValueStringProcessor()

            parameters.append( {
                'name' : p.GetName(),
                'default' : p.GetDefaultValue(),
                'default_processed' : p.GetDefaultValue( with_processing = True ),
                'default_processor' : json.loads( processor.DumpToString() ),
                'is_ephemeral' : p.IsEphemeralToken(),
            } )


        # (a URL missing the defaulted parameters, as the reference fills them in)
        normalised = { url : url_class.Normalise( url ) for url in NORMALISE_EXAMPLES }
        normalised_for_server = { url : url_class.Normalise( url, for_server = True ) for url in NORMALISE_EXAMPLES }

        url_classes.append( { 'name' : url_class.GetName(), 'parameters' : parameters, 'normalised' : normalised, 'normalised_for_server' : normalised_for_server } )


    return {
        'db_version' : db_version,
        'tables' : tables,
        'stored_objects' : listing,
        'nested_versions' : sorted( list( v ) for v in nested_versions( [ raw[ 53 ][1], raw[ 155 ][1], [ s[2] for s in raw[ 'sessions' ] ] ], set() ) ),
        'sessions' : sessions,
        'executable_calls' : calls,
        'url_classes' : url_classes,
    }


def upgrade_vectors_697():
    """The reference's upgrades of hand-made older objects, as input/output pairs."""

    from hydrus.client import ClientStrings
    from hydrus.core import HydrusSerialisable

    context = HydrusSerialisable.DeserialisationContext( True, set(), log_trusted_whitelist_violations = False )

    def as_json( obj ):

        return json.loads( obj.DumpToString() )


    prefix = ClientStrings.StringProcessor()
    prefix.SetProcessingSteps( [ ClientStrings.StringConverter( conversions = [ ( ClientStrings.STRING_CONVERSION_PREPEND_TEXT, 'x:' ) ], example_string = 'a' ) ] )
    prefix_processor = as_json( prefix )
    rule = [ 159, 1, [ 5, '%hash%', prefix_processor ] ]
    rules = [ 26, 3, [ [ 2, rule ] ] ]
    string_match = as_json( ClientStrings.StringMatch( match_type = ClientStrings.STRING_MATCH_FIXED, match_value = 'view', example_string = 'view' ) )
    converter = as_json( ClientStrings.StringConverter() )

    vectors = []

    def vector( name, stored, keep = None ):

        obj = HydrusSerialisable.CreateFromSerialisableTuple( stored, context )
        upgraded = json.loads( obj.DumpToString() )

        if keep is not None:

            upgraded = keep( upgraded )


        vectors.append( { 'name' : name, 'stored' : stored, 'upgraded' : upgraded } )


    vector( 'local process call v1', [ 157, 1, [ 'prog', [ '%hash%' ], rules, 20, True, False, False ] ] )
    vector( 'local process call v2', [ 157, 2, [ 'prog', [ '%hash%' ], rules, 20, True, False ] ] )

    socket_v1 = [ 156, 'a call', 1, [ 'ab' * 32, 1, [ 157, 1, [ 'prog', [ '%hash%' ], rules, 20, False, True, True ] ] ] ]
    # (the new page parser gets a random key; only its presence and name are compared)
    vector( 'callable socket v1', socket_v1, keep = lambda u: [ u[0], u[1], u[2], u[3][:3] + [ [ u[3][3][0], u[3][3][1], u[3][3][2] ] ] ] )

    vector( 'url class parameter v2 with a converter', [ 127, 2, [ 's', string_match, False, 'view', converter ] ] )
    vector( 'url class parameter v2 with a processor', [ 127, 2, [ 's', string_match, False, 'view', prefix_processor ] ] )
    vector( 'url class parameter v1', [ 127, 1, [ 's', string_match, 'view' ] ] )

    return vectors


def dump_697( dbs ):

    check_version( 697 )

    from hydrus.client import ClientOptions

    expected = { 'reference_version' : 697 }

    for ( name, db_dir ) in dbs:

        expected[ name ] = read_697( db_dir )


    expected[ 'upgrade_vectors' ] = upgrade_vectors_697()

    from hydrus.core import HydrusSerialisable

    # (as dump_legacy_expectations.py records v688's)
    expected[ 'serialisable_types' ] = [
        [ v, k[ len( 'SERIALISABLE_TYPE_' ): ].lower(), HydrusSerialisable.SERIALISABLE_TYPES_TO_OBJECT_TYPES[ v ].SERIALISABLE_VERSION if v in HydrusSerialisable.SERIALISABLE_TYPES_TO_OBJECT_TYPES else None ]
        for ( k, v ) in sorted( vars( HydrusSerialisable ).items(), key = lambda kv: kv[1] if isinstance( kv[1], int ) else -1 )
        if k.startswith( 'SERIALISABLE_TYPE_' ) and isinstance( v, int )
    ]
    expected[ 'client_options_default_keys' ] = { group : sorted( keys ) for ( group, keys ) in default_option_keys( ClientOptions.ClientOptions() ).items() }

    return expected


def default_option_keys( options ):

    out = {}

    for ( group, values ) in options._dictionary.items():

        if isinstance( values, dict ):

            out[ group ] = [ str( k ) for k in values.keys() ]



    return out


# --- packing --------------------------------------------------------------

def unpack( name, db_dir ):

    os.makedirs( db_dir, exist_ok = True )

    with tarfile.open( os.path.join( OUT_DIR, name + '.tar.gz' ) ) as tar:

        tar.extractall( db_dir, filter = 'data' )



def pack( db_dir, name ):

    keep = [ 'client.db', 'client.caches.db', 'client.mappings.db', 'client.master.db', 'client_files' ]

    for leftover in ( '-wal', '-shm' ):

        for db_name in keep[ :4 ]:

            if os.path.exists( os.path.join( db_dir, db_name + leftover ) ):

                raise Exception( f'{db_name}{leftover} still exists; client did not shut down cleanly' )




    def normalise( ti ):

        ti.uid = ti.gid = 0
        ti.uname = ti.gname = ''

        return ti


    tar_path = os.path.join( OUT_DIR, name + '.tar.gz' )

    with tarfile.open( tar_path, 'w:gz' ) as tar:

        for entry in keep:

            tar.add( os.path.join( db_dir, entry ), arcname = entry, filter = normalise )



    print( f'wrote {tar_path} ({os.path.getsize( tar_path )} bytes)' )


# --- driver ---------------------------------------------------------------

def step( args ):
    """One boot, in this (fresh) interpreter."""

    hydrus697 = args.hydrus697 if args.step != 'extend' else None
    driver = use_reference( hydrus697 )

    if args.step == 'dump':

        # (the client boots on a scratch copy; the fixtures are only read)
        scratch = tempfile.mkdtemp( prefix = 'hydrus697_dump_' )
        dbs = [ tuple( pair.split( '=', 1 ) ) for pair in args.dbs ]

        expected = driver.run_client( os.path.join( scratch, 'db' ), lambda s: dump_697( dbs ) )

        with open( os.path.join( OUT_DIR, 'v697.expected.json' ), 'w' ) as f:

            json.dump( expected, f, indent = 1, sort_keys = True, ensure_ascii = False )
            f.write( '\n' )


        shutil.rmtree( scratch )

        return


    hook = { 'extend' : extend_688, 'upgrade' : boot_697, 'resave' : resave_697 }[ args.step ]

    driver.run_client( args.db, hook )


def main():

    parser = argparse.ArgumentParser()
    parser.add_argument( '--hydrus697', default = os.environ.get( 'HYDRUS697' ), help = 'a checkout of the v697 reference' )
    parser.add_argument( '--python697', default = sys.executable, help = 'the interpreter for the v697 reference (default: this one)' )
    parser.add_argument( '--step', choices = [ 'extend', 'upgrade', 'resave', 'dump' ], help = argparse.SUPPRESS )
    parser.add_argument( '--db', help = argparse.SUPPRESS )
    parser.add_argument( '--dbs', nargs = '*', help = argparse.SUPPRESS )
    args = parser.parse_args()

    if args.step is not None:

        step( args )

        return


    if args.hydrus697 is None or not os.path.exists( os.path.join( args.hydrus697, 'hydrus', 'hydrus_client_boot.py' ) ):

        parser.error( 'pass --hydrus697 (or set HYDRUS697) to a checkout of the v697 reference' )


    hydrus697 = os.path.abspath( args.hydrus697 )
    env = dict( os.environ )
    env.setdefault( 'QT_QPA_PLATFORM', 'offscreen' )

    def run( python, *step_args ):

        subprocess.run( [ python, os.path.abspath( __file__ ), '--hydrus697', hydrus697, *step_args ], check = True, env = env, cwd = REPO_ROOT )


    work = tempfile.mkdtemp( prefix = 'hydrus_v697_fixtures_' )
    keep = {}

    for ( name, source, python, step_name ) in [
        ( 'v688_extended', 'basic', sys.executable, 'extend' ),
        ( 'v697_upgraded', 'v688_extended', args.python697, 'upgrade' ),
        ( 'v697_resaved', 'v697_upgraded', args.python697, 'resave' ),
    ]:

        db_dir = os.path.join( work, name )
        unpack( source, db_dir )
        run( python, '--step', step_name, '--db', db_dir )
        pack( db_dir, name )

        # (read from a fresh unpack, as the tests see it)
        keep[ name ] = os.path.join( work, name + '_packed' )
        unpack( name, keep[ name ] )


    run( args.python697, '--step', 'dump', '--dbs', *[ f'{name}={path}' for ( name, path ) in keep.items() ] )

    shutil.rmtree( work )


if __name__ == '__main__':

    main()
